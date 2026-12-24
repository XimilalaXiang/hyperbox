//! One independent calendar loop per account: a window refresh every `poll` of the source,
//! then the queued event actions. Each action is sent in queue order per object with the mail
//! error table: `Offline` and `Server` wait and retry, a `Retry-After` holds the whole account,
//! `Auth` pauses the actions until sign-in, a local failure (a keyring prompt the person
//! dismissed, no client setup) pauses them until the person asks for a sync, and only a
//! provider's refusal rolls the change back (it is never retried). A `Blocked` refresh or
//! change pauses the whole calendar, reads and changes, until
//! [`Engine::retry_service`](crate::Engine::retry_service) (contract v14d); the mail goes on.
//!
//! Writes (contract v16b, docs/adr/0016 D6). The engine writes whole objects: it reads the
//! object as the provider has it after the changes sent so far (`ObjectCopy::Sent`), applies
//! the action through `hyperbox_ical::scope` (or builds the new object of a create), and sends
//! each object with `put` or `delete`, the stored copy as `previous`. A newer provider copy is
//! a conflict: the person's copy stays and both are kept for the person to pick
//! ([`Event::CalendarConflict`]). A guest's answer and remove go by the event the person saw
//! until the conflict choices (contract v16c). A source that cannot write yet keeps every change queued. When the source's
//! server does not send invitations and answers (`Scheduling::Imip`), the engine
//! queues the iTIP messages of each change the provider took in the account's Outbox, once
//! per change (`imip.rs`), and applies the REPLY and CANCEL that come by mail, and the
//! person's answer to an invitation from mail, to the provider's copy (`received.rs`).
//!
//! Saving rules (docs/adr/0016 D5). Each page is staged in the account's checkpoint in one
//! transaction, with the position of the next page: a cut resumes there. A `Delta` page set
//! saves its rows and its cursor together; a snapshot (`Window`, `Collection`) saves its rows
//! with the refresh's generation, and the last page commits the cursor and removes the synced
//! rows of the covered set that the generation did not see. Nothing is published before the
//! last page, so a cut snapshot leaves the old cursor and the old rows. A temporary fault in
//! the middle of a page set stops the refresh and keeps the staged pages: the next refresh
//! resumes at the saved page. A `more` page whose cursor repeats is `Server`: the calendar
//! keeps its rows and cursor and is read again at the next refresh. A refresh in which a
//! calendar failed reports the fault for the account, also when the other calendars saved.
pub(crate) mod imip;
mod object;
mod received;
pub use hyperbox_core::contract::calendar::CalendarObject;
pub use object::{Write, build, edit, object};

use crate::{AccountState, CalendarOutcome, Event, Service, account::Worker};
use hyperbox_core::contract::{Error, Result, calendar::*, store::ObjectCopy};
use hyperbox_ical::scope::Action;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tokio::sync::watch;
use tokio::time::Instant;

/// What makes the window sync wait: a metered connection and power-saver hold the background
/// window syncs only, never a person's refresh.
pub(crate) struct Held {
    pub metered: watch::Receiver<bool>,
    pub power_saver: watch::Receiver<bool>,
}

impl Held {
    /// Whether a window sync waits now. `asked` is true when a person asked for it.
    fn now(&mut self, asked: bool) -> bool {
        let metered = *self.metered.borrow_and_update();
        let power_saver = *self.power_saver.borrow_and_update();
        (metered || power_saver) && !asked
    }

    /// The next change of either state. An error when the engine is gone.
    async fn changed(&mut self) -> std::result::Result<(), watch::error::RecvError> {
        tokio::select! {
            changed = self.metered.changed() => changed,
            changed = self.power_saver.changed() => changed,
        }
    }
}

pub(crate) async fn run(worker: &Worker, source: Arc<dyn CalendarSource>, mut held: Held) {
    let signals = &worker.signals;
    let poll = source.capabilities().poll;
    // A new calendar source gets one try.
    worker.unblock(Service::Calendar);
    let mut sync_at = Instant::now();
    // True from a person's refresh until its window sync ends: power-saver does not hold it.
    let mut asked = false;
    // False while the actions wait for the person (a sign-in, an unlocked keyring): reads go on
    // (the write grant is its own secret).
    let mut writes = true;
    // The requests the app heard wait on this computer (a source that cannot write yet).
    let mut told = HashSet::new();
    loop {
        let mut synced = true;
        // Metering and power-saver hold the background reads only; queued changes still go.
        if Instant::now() >= sync_at && !held.now(asked) {
            let _ = worker.events.send(Event::CalendarState {
                account: worker.account,
                state: AccountState::Syncing,
            });
            let refresh = refresh(worker, source.as_ref());
            tokio::pin!(refresh);
            let result = loop {
                tokio::select! {
                    result = &mut refresh => break Some(result),
                    changed = held.changed() => {
                        if changed.is_err() {
                            return;
                        }
                        if held.now(asked) {
                            break None;
                        }
                    }
                }
            };
            let Some(result) = result else {
                continue;
            };
            asked = false;
            sync_at = Instant::now() + worker.calendar_poll(poll);
            // A calendar that failed keeps the account from showing as synced; the changes of
            // the others are saved, and the queued changes still go.
            synced = result.is_ok();
            // The whole refresh failed, not one calendar. An offline or busy server comes and goes,
            // and the app shows it.
            if let Err(error) = &result
                && !error.is_transient()
            {
                log::warn!("A calendar refresh failed: {error}");
            }
            let result = result.and_then(|failure| failure.map_or(Ok(()), Err));
            if let Err(error) = &result {
                worker.block(Service::Calendar, error);
            }
            report(worker, &result);
            if matches!(result, Err(Error::Auth(_))) {
                loop {
                    tokio::select! {
                        biased;
                        _ = signals.calendar_online.notified() => {},
                        _ = signals.calendar_wake.notified() => break,
                    }
                }
                sync_at = Instant::now();
                asked = true;
                writes = true;
                continue;
            }
        }
        let mut send_at = None;
        if synced && writes && !worker.is_blocked(Service::Calendar) {
            match drain(worker, source.as_ref(), &mut told).await {
                Ok(drained) => {
                    send_at = drained.wait.map(|at| worker.clock.instant(at));
                    writes = !drained.held;
                    // Google makes the video room after it saves the event: read it again soon.
                    if drained.meet_pending {
                        sync_at = sync_at.min(Instant::now() + MEET_REFRESH);
                    }
                    // A message from mail changed the provider's copy: the week shows it.
                    if drained.received {
                        sync_at = Instant::now();
                    }
                }
                Err(error) => {
                    log::warn!("A calendar change waits: {error}");
                    send_at = Some(Instant::now() + LOCAL_RETRY);
                }
            }
        }
        if worker.is_blocked(Service::Calendar) {
            // Neither the poll nor a wake tries it again: only `retry_service` clears it.
            while worker.is_blocked(Service::Calendar) {
                signals.calendar_wake.notified().await;
            }
            sync_at = Instant::now();
            asked = true;
            writes = true;
            continue;
        }
        let held_now = held.now(asked);
        tokio::select! {
            _ = tokio::time::sleep_until(sync_at), if !held_now => {},
            _ = sleep_until_some(send_at) => {},
            _ = signals.calendar_wake.notified() => {
                sync_at = Instant::now();
                asked = true;
                writes = true;
            },
            _ = signals.calendar_online.notified() => sync_at = Instant::now(),
            _ = signals.calendar_kick.notified() => {},
            changed = held.changed() => if changed.is_err() { return },
        }
    }
}

/// A local store failure: the actions wait this long before the next try.
const LOCAL_RETRY: Duration = Duration::from_secs(5);
/// After a change that waits for its video room, the next refresh comes this soon.
const MEET_REFRESH: Duration = Duration::from_secs(15);
const MAX_BACKOFF_MS: i64 = 5 * 60 * 1000;

async fn sleep_until_some(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

fn report(worker: &Worker, result: &Result<()>) {
    let state = match result {
        Ok(()) => AccountState::Idle,
        Err(Error::Auth(_)) => AccountState::SignInNeeded,
        Err(Error::Blocked { reason, help }) => AccountState::Blocked {
            reason: *reason,
            help: help.clone(),
        },
        Err(error) if error.is_transient() => AccountState::Offline(error.clone()),
        Err(error) => AccountState::Failed(error.clone()),
    };
    let _ = worker.events.send(Event::CalendarState {
        account: worker.account,
        state,
    });
}

/// What one drain did.
#[derive(Default)]
struct Drained {
    /// The next action is due at this time (Unix milliseconds).
    wait: Option<i64>,
    /// The actions wait for the person: the write grant was refused, or its session did not
    /// open on this computer. [`Engine::sync_calendar`](crate::Engine::sync_calendar) and
    /// [`Engine::wake`](crate::Engine::wake) try again.
    held: bool,
    /// A sent create or edit waits for its video room.
    meet_pending: bool,
    /// An iTIP message from mail changed the provider's copy: the rows come with a refresh.
    received: bool,
}

/// Sends the account's due actions, one at a time. Stops at the first action that must wait,
/// and sends nothing while the provider asked to wait. A source that cannot write sends
/// nothing and drops nothing: the app hears once of each change that waits on this computer
/// (`told`).
async fn drain(
    worker: &Worker,
    source: &dyn CalendarSource,
    told: &mut HashSet<String>,
) -> Result<Drained> {
    let account = worker.account;
    let capabilities = source.capabilities();
    let mut drained = Drained::default();
    if !capabilities.writes {
        let requests = worker
            .db
            .call(move |db| db.store.queued_calendar_requests(account))
            .await?;
        told.retain(|r| requests.contains(r));
        for request in requests {
            if told.insert(request.clone()) {
                notify(
                    worker,
                    CalendarOutcome::Waiting {
                        request,
                        message: "Hyperbox cannot send changes to this calendar yet. Your change is kept on this computer.".into(),
                    },
                );
            }
        }
        return Ok(drained);
    }
    loop {
        let now = worker.clock.now_ms();
        let throttled_until = worker.calendar_throttle.load(Ordering::Relaxed);
        if now < throttled_until {
            drained.wait = Some(throttled_until);
            return Ok(drained);
        }
        let queued = match worker
            .db
            .call(move |db| db.store.next_calendar_action(account, now))
            .await?
        {
            NextAction::Idle => return Ok(drained),
            NextAction::Wait(at) => {
                drained.wait = Some(at);
                return Ok(drained);
            }
            NextAction::Due(queued) => *queued,
        };
        let id = queued.id;
        worker
            .db
            .call(move |db| db.store.start_calendar_action(id))
            .await?;
        let sent = send(worker, source, &capabilities, &queued).await;
        drained.received |= matches!(queued.action.change, Change::Itip { .. })
            && matches!(sent, Ok(Taken::Applied(Some(_))));
        if settle(worker, queued, sent, &mut drained).await? {
            return Ok(drained);
        }
    }
}

fn gone() -> Error {
    Error::NotFound("This event was deleted on another device.".into())
}

/// How the provider took a send; an error says why it did not.
enum Taken {
    /// The write of the action's object, when there is one.
    Applied(Option<Written>),
    /// The provider's copy is newer.
    Conflict(Box<CalendarObject>),
}

/// One send.
async fn send(
    worker: &Worker,
    source: &dyn CalendarSource,
    capabilities: &CalendarCapabilities,
    queued: &QueuedAction,
) -> Result<Taken> {
    let action = &queued.action;
    let (calendar, request) = (action.calendar.as_str(), action.request.as_str());
    let written = match &action.change {
        Change::Answer(answer) => return respond(worker, source, queued, *answer).await,
        Change::Keep => return keep(worker, source, queued).await,
        Change::Itip {
            method,
            ics,
            sender,
        } => return received::send(worker, source, queued, *method, ics, sender).await,
        // A guest removes its own copy of the event it saw.
        Change::Remove => source.delete(calendar, &action.uid, &action.etag).await?,
        Change::Create(new) => {
            let object = object::created(&queued.key, new, &address(worker).await?)?;
            let written = source.put(calendar, &object, None, request).await?;
            if matches!(written, WriteResult::Applied(_)) && by_mail(source) {
                imip::queue(worker, request, &object::invitation(&object)).await?;
            }
            written
        }
        Change::Edit(_) | Change::Delete => {
            return write(worker, source, capabilities, queued).await;
        }
    };
    Ok(match written {
        WriteResult::Applied(written) => Taken::Applied(Some(written)),
        WriteResult::Conflict(copy) => Taken::Conflict(copy),
    })
}

/// An edit or a delete: the object as the provider has it, the action on it, and its writes in
/// order (a split writes its new series first).
async fn write(
    worker: &Worker,
    source: &dyn CalendarSource,
    capabilities: &CalendarCapabilities,
    queued: &QueuedAction,
) -> Result<Taken> {
    let (previous, address) = sent(worker, queued).await?;
    let action = &queued.action;
    let mut change = action.change.clone();
    // The provider makes the video room (contract v15): the edit asks for it on the item.
    let meet = match &mut change {
        Change::Edit(edit) => std::mem::take(&mut edit.add_meet),
        _ => false,
    };
    if meet && !capabilities.conferences.contains(&ConferenceKind::Meet) {
        return Err(Error::Rejected(
            "Hyperbox cannot add a video meeting to an event in this calendar.".into(),
        ));
    }
    let (writes, messages) = object::planned(
        &previous,
        &Action {
            occurrence: queued.key.recurrence_id.clone(),
            scope: action.scope,
            change,
            request: action.request.clone(),
            account: address,
        },
    )?;
    // A split's new series comes first: the last write is the action's own object. A replay
    // finds the new series made (the provider's own event: done) and goes on.
    let calendar = action.calendar.as_str();
    let mut end = None;
    let mut made: Option<(String, Written)> = None;
    for write in writes {
        let result = match write {
            Write::Create(object) => {
                // A replay can find the new series changed on another device since its first
                // write: it is made, and the split goes on. That copy is the other device's,
                // so it is never undone: two series can show the same occurrences, but none
                // is lost.
                match source.put(calendar, &object, None, &action.request).await? {
                    WriteResult::Applied(written) => {
                        made = Some((object.uid.clone(), written.clone()));
                        Ok(WriteResult::Applied(written))
                    }
                    WriteResult::Conflict(_) => Ok(WriteResult::Applied(Written::default())),
                }
            }
            Write::Put(mut object) => {
                if meet {
                    object::ask_meet(&mut object, queued.key.recurrence_id.as_deref());
                }
                (source.put(calendar, &object, Some(&previous), &action.request)).await
            }
            Write::Delete { uid, revision, .. } => {
                let revision = revision.as_deref().unwrap_or_default();
                source.delete(calendar, &uid, revision).await
            }
            Write::Series { .. } => Err(Error::Rejected(
                "Change the whole series in the provider's own calendar app.".into(),
            )),
        };
        // A split is never left half done: when the action ends here, its new series goes;
        // but not when the old series already ends before the split (its first write was
        // stored, and another device changed it before the replay): then the new series
        // holds those occurrences, and it stays.
        let split = queued.key.recurrence_id.as_deref();
        let ends = match &result {
            Ok(WriteResult::Conflict(copy)) => split.is_none_or(|rid| object::runs_from(copy, rid)),
            Ok(WriteResult::Applied(_)) => false,
            Err(error) => !waits(error),
        };
        if ends && let Some((uid, written)) = made.take() {
            undo(source, calendar, &uid, &written).await?;
        }
        match result? {
            WriteResult::Applied(written) => end = Some(written),
            WriteResult::Conflict(copy) => return Ok(Taken::Conflict(copy)),
        }
    }
    if by_mail(source) {
        imip::queue(worker, &action.request, &messages).await?;
    }
    Ok(Taken::Applied(end))
}

/// The engine sends this source's invitations and answers by mail (iMIP). Asked after a
/// write: a CalDAV source learns it before its first write.
fn by_mail(source: &dyn CalendarSource) -> bool {
    source.capabilities().scheduling == Scheduling::Imip
}

/// The object the provider has after the changes sent so far, and the account's address.
async fn sent(worker: &Worker, queued: &QueuedAction) -> Result<(CalendarObject, String)> {
    let (calendar, uid) = (queued.calendar, queued.key.uid.clone());
    let stored = worker
        .db
        .call(move |db| db.store.calendar_object(calendar, &uid, ObjectCopy::Sent))
        .await?;
    let address = address(worker).await?;
    let (info, items) = stored.ok_or_else(gone)?;
    Ok((build(info, items)?, address))
}

/// A guest's answer (contract v16c): `hyperbox_ical::scope` finds the items whose own answer
/// changes (one occurrence, the series, or each later occurrence), and the provider sets the
/// account's own entry on each. Only the first tells the organizer. An event that is gone
/// takes no answer: it rolls back.
async fn respond(
    worker: &Worker,
    source: &dyn CalendarSource,
    queued: &QueuedAction,
    answer: Rsvp,
) -> Result<Taken> {
    let not_found = |error| match error {
        Error::NotFound(message) => Error::Rejected(message),
        error => error,
    };
    let (previous, address) = sent(worker, queued).await.map_err(not_found)?;
    // The provider marks the account's own attendee: an alias of the account's address answers.
    let own = (previous.master.iter().chain(&previous.overrides))
        .flat_map(|i| &i.event.details.guests)
        .find(|g| g.is_self && !g.email.trim().is_empty())
        .map(|g| g.email.clone());
    let action = &queued.action;
    let (writes, messages) = object::planned(
        &previous,
        &Action {
            occurrence: queued.key.recurrence_id.clone(),
            scope: action.scope,
            change: Change::Answer(answer),
            request: action.request.clone(),
            account: own.unwrap_or(address),
        },
    )
    .map_err(not_found)?;
    let mut keys = Vec::new();
    for write in writes {
        let Write::Put(answered) = write else {
            return Err(Error::Rejected(
                "Answer this invitation in the provider's own calendar app.".into(),
            ));
        };
        let before = |key: &ItemKey| {
            (previous.master.iter().chain(&previous.overrides)).find(|i| i.key == *key)
        };
        let items = answered.master.iter().chain(&answered.overrides);
        keys.extend(
            items
                .filter(|i| {
                    before(&i.key)
                        .is_none_or(|b| b.event.details.response != i.event.details.response)
                })
                .map(|i| i.key.clone()),
        );
    }
    let mut end = Written {
        handle: previous.handle.clone(),
        ..Written::default()
    };
    for (at, key) in keys.iter().enumerate() {
        match (source.respond(&action.calendar, key, answer, at == 0).await).map_err(not_found)? {
            WriteResult::Applied(written) => {
                if key.recurrence_id.is_none() {
                    end.conference = written.conference;
                }
                // A source that writes whole objects (CalDAV) gives the whole object after
                // each answer, also of one occurrence: its version and text are the next base.
                if written.raw.is_some() {
                    end.revision = written.revision;
                    end.raw = written.raw;
                    end.items = written.items;
                } else {
                    if key.recurrence_id.is_none() {
                        end.revision = written.revision;
                    }
                    end.items.extend(written.items);
                }
            }
            WriteResult::Conflict(copy) => return Ok(Taken::Conflict(copy)),
        }
    }
    // The server stored the answer and tells nobody: the REPLY goes by mail.
    if by_mail(source) {
        imip::queue(worker, &action.request, &messages).await?;
    }
    Ok(Taken::Applied((!keys.is_empty()).then_some(end)))
}

/// "Keep mine" (contract v16c): the person's copy over the provider's copy that the conflict
/// keeps, so only what differs from it is written; a newer provider copy is a conflict again.
/// Gone there: the person's copy is made again. Deleted here: the provider's copy goes.
async fn keep(
    worker: &Worker,
    source: &dyn CalendarSource,
    queued: &QueuedAction,
) -> Result<Taken> {
    let (account, calendar, uid) = (worker.account, queued.calendar, queued.key.uid.clone());
    let (copies, local, answered) = worker
        .db
        .call(move |db| {
            let copies = db.store.calendar_conflict(calendar, &uid)?;
            let local = db
                .store
                .calendar_object(calendar, &uid, ObjectCopy::Local)?;
            let answered = db.queue.own_answers(account, calendar, &uid)?;
            Ok((copies, local, answered))
        })
        .await?;
    // Picked already (an undo, a replay after the provider took it): nothing to send.
    let Some(copies) = copies else {
        return Ok(Taken::Applied(None));
    };
    let local = local.map(|(info, items)| build(info, items)).transpose()?;
    let (calendar, request) = (
        queued.action.calendar.as_str(),
        queued.action.request.as_str(),
    );
    let written = match (local, copies.remote) {
        (Some(mut mine), Some(theirs)) => {
            mine.revision.clone_from(&theirs.revision);
            mine.handle.clone_from(&theirs.handle);
            object::over(&mut mine, theirs.raw.clone(), &answered)?;
            source.put(calendar, &mine, Some(&theirs), request).await?
        }
        (Some(mut mine), None) => {
            mine.revision = None;
            mine.handle.clear();
            let base = mine.raw.take();
            object::over(&mut mine, base, &answered)?;
            source.put(calendar, &mine, None, request).await?
        }
        (None, Some(theirs)) => {
            let revision = theirs.revision.as_deref().unwrap_or_default();
            match source.delete(calendar, &theirs.uid, revision).await {
                Err(Error::NotFound(_)) => return Ok(Taken::Applied(None)),
                deleted => deleted?,
            }
        }
        (None, None) => return Ok(Taken::Applied(None)),
    };
    Ok(match written {
        WriteResult::Applied(written) => Taken::Applied(Some(written)),
        WriteResult::Conflict(copy) => Taken::Conflict(copy),
    })
}

/// An error after which the action stays queued and is sent again.
fn waits(error: &Error) -> bool {
    matches!(
        error,
        Error::Offline(_)
            | Error::SendUnconfirmed
            | Error::Server { .. }
            | Error::Storage(_)
            | Error::Auth(_)
            | Error::Blocked { .. }
    )
}

/// Deletes the new series of a split whose old series was not changed. An error that waits
/// keeps the action queued: its replay finds the new series and tries again. A newer copy of
/// the new series (a change on another device) stays.
async fn undo(
    source: &dyn CalendarSource,
    calendar: &str,
    uid: &str,
    written: &Written,
) -> Result<()> {
    let revision = written.revision.as_deref().unwrap_or_default();
    match source.delete(calendar, uid, revision).await {
        Ok(_) | Err(Error::NotFound(_)) => Ok(()),
        Err(error) if waits(&error) => Err(error),
        Err(error) => {
            log::warn!("The new series of a split stays: {error}");
            Ok(())
        }
    }
}

/// The account's address: the organizer of what it makes.
async fn address(worker: &Worker) -> Result<String> {
    let account = worker.account;
    worker
        .db
        .call(move |db| {
            let accounts = db.store.accounts()?;
            let address = accounts.into_iter().find(|a| a.id == account);
            Ok(address.map(|a| a.address).unwrap_or_default())
        })
        .await
}

/// Saves how a send ended and tells the app. True when the actions must stop for now.
async fn settle(
    worker: &Worker,
    queued: QueuedAction,
    sent: Result<Taken>,
    drained: &mut Drained,
) -> Result<bool> {
    let QueuedAction {
        id,
        calendar,
        key,
        action,
        attempts,
        ..
    } = queued;
    let request = action.request;
    let (end, outcome) = match sent {
        Ok(Taken::Applied(written)) => {
            let room = written.as_ref().and_then(|w| w.conference.as_ref());
            let meet_failed = room.is_some_and(|r| r.state == RoomState::Failed);
            drained.meet_pending |= room.is_some_and(|r| r.state == RoomState::Pending);
            (
                ActionEnd::Applied(written),
                CalendarOutcome::Sent {
                    request,
                    meet_failed,
                },
            )
        }
        Ok(Taken::Conflict(copy)) => (
            ActionEnd::Conflict(Some(copy)),
            CalendarOutcome::Conflict {
                requests: Vec::new(),
                message: "This event changed on another device. Your version is kept.".into(),
            },
        ),
        Err(Error::Offline(_) | Error::SendUnconfirmed) => {
            drained.wait = Some(retry(worker, id, attempts, None).await?);
            return Ok(true);
        }
        // A local failure never reached the provider: the write session did not open (the
        // person dismissed the keyring prompt, the client setup is missing). A timed retry
        // would prompt again and again, so the changes wait until the person asks for a sync.
        Err(Error::Storage(message)) => {
            log::warn!("Calendar changes wait for a sync: {message}");
            drained.held = true;
            return Ok(true);
        }
        Err(Error::Server { retry_after, .. }) => {
            let at = retry(worker, id, attempts, retry_after).await?;
            if retry_after.is_some() {
                worker.calendar_throttle.fetch_max(at, Ordering::Relaxed);
            }
            drained.wait = Some(at);
            return Ok(true);
        }
        Err(Error::Auth(message)) => {
            notify(worker, CalendarOutcome::NeedsSignIn { request, message });
            drained.held = true;
            return Ok(true);
        }
        // The change stays queued; the calendar waits for `retry_service`.
        Err(error @ Error::Blocked { .. }) => {
            worker.block(Service::Calendar, &error);
            report(worker, &Err(error));
            drained.held = true;
            return Ok(true);
        }
        // The event is gone: a delete or a remove is done; any other change is a conflict
        // with nothing on the provider's side.
        Err(Error::NotFound(_)) if matches!(action.change, Change::Delete | Change::Remove) => (
            ActionEnd::Applied(None),
            CalendarOutcome::Sent {
                request,
                meet_failed: false,
            },
        ),
        Err(Error::NotFound(message)) => (
            ActionEnd::Conflict(None),
            CalendarOutcome::Conflict {
                requests: Vec::new(),
                message: format!("{message} Your version is kept."),
            },
        ),
        Err(error) => (
            ActionEnd::Rejected,
            CalendarOutcome::Failed {
                requests: Vec::new(),
                message: refusal(&error),
            },
        ),
    };
    // The provider answered: only the save is tried again. A second send of a change it took
    // can meet its own result as a newer version: a conflict that drops the later changes.
    let conflict = matches!(end, ActionEnd::Conflict(_));
    if conflict {
        mark_answers(worker, calendar, &key.uid).await?;
    }
    let kept = matches!(
        (&action.change, &end),
        (Change::Keep, ActionEnd::Applied(_))
    );
    let ended = loop {
        let attempt = end.clone();
        match worker
            .db
            .call(move |db| db.store.finish_calendar_action(id, attempt))
            .await
        {
            Err(Error::Storage(error)) => {
                log::warn!("A sent calendar change waits to be saved: {error}");
                tokio::time::sleep(LOCAL_RETRY).await;
            }
            ended => break ended?,
        }
    };
    // After the save: a replay of a cut "Keep mine" still finds its marks.
    if kept {
        let (account, uid) = (worker.account, key.uid.clone());
        (worker.db)
            .call(move |db| db.queue.clear_own_answers(account, calendar, &uid))
            .await?;
    }
    if conflict {
        let _ = worker.events.send(Event::CalendarConflict {
            account: worker.account,
            calendar,
            uid: key.uid,
        });
    }
    notify(
        worker,
        match outcome {
            CalendarOutcome::Failed { message, .. } => CalendarOutcome::Failed {
                requests: ended,
                message,
            },
            CalendarOutcome::Conflict { message, .. } => CalendarOutcome::Conflict {
                requests: ended,
                message,
            },
            sent => sent,
        },
    );
    Ok(false)
}

/// Before a conflict drops the queued changes on the object `uid`, marks the items whose own
/// answer they gave: "Keep mine" writes those answers, and no other. The store's copy
/// "as sent" holds the rows as they were before the first queued change, so the marks do not
/// depend on the stored text, which a sync during the conflict replaces. A conflict that opens
/// replaces the object's older marks; a conflict that stays open (a "Keep mine" that met a
/// newer copy) keeps them. Saved before the conflict: a cut between the two marks the same
/// items again at the replay.
async fn mark_answers(worker: &Worker, calendar: i64, uid: &str) -> Result<()> {
    let (account, uid) = (worker.account, uid.to_owned());
    worker
        .db
        .call(move |db| {
            let open = db.store.calendar_conflict(calendar, &uid)?.is_some();
            let items = |copy| {
                let object = db.store.calendar_object(calendar, &uid, copy)?;
                Ok::<_, Error>(object.map(|(_, items)| items).unwrap_or_default())
            };
            let answered = object::answered(&items(ObjectCopy::Local)?, &items(ObjectCopy::Sent)?);
            db.queue
                .mark_own_answers(account, calendar, &uid, &answered, !open)
        })
        .await
}

async fn retry(worker: &Worker, id: i64, attempts: u32, retry_after: Option<u64>) -> Result<i64> {
    let at = worker.clock.now_ms() + backoff_ms(attempts, retry_after);
    worker
        .db
        .call(move |db| db.store.retry_calendar_action(id, at))
        .await?;
    Ok(at)
}

fn backoff_ms(attempts: u32, retry_after: Option<u64>) -> i64 {
    let exponential = 2_000_i64.saturating_mul(1 << attempts.min(8));
    let server = retry_after.map_or(0, |s| i64::try_from(s).unwrap_or(i64::MAX / 2) * 1000);
    exponential.min(MAX_BACKOFF_MS).max(server)
}

/// Text for people: the provider's words for a refusal.
fn refusal(error: &Error) -> String {
    match error {
        Error::Rejected(m) | Error::Invalid(m) | Error::NotFound(m) => m.clone(),
        _ => "The calendar did not accept this change.".into(),
    }
}

fn notify(worker: &Worker, outcome: CalendarOutcome) {
    let _ = worker.events.send(Event::CalendarAction {
        account: worker.account,
        outcome,
    });
}

/// The window the engine keeps (UTC): from the start of the month one year back to the end of
/// the month two years ahead of `now`. Whole months, so a windowed backend (Google) reads one
/// new window snapshot a month, not one a day.
pub fn window(now: i64) -> Result<CalendarRange> {
    use jiff::{Timestamp, ToSpan, tz::TimeZone};
    let month = Timestamp::from_millisecond(now)
        .map_err(|e| Error::Invalid(e.to_string()))?
        .to_zoned(TimeZone::UTC)
        .date()
        .first_of_month();
    let bound = |months: i64| -> Result<_> {
        let day = month
            .checked_add(months.months())
            .map_err(|e| Error::Invalid(e.to_string()))?;
        let ms = TimeZone::UTC
            .to_timestamp(day.at(0, 0, 0, 0))
            .map_err(|e| Error::Invalid(e.to_string()))?
            .as_millisecond();
        Ok((ms, day.to_string()))
    };
    let (start_ms, start_date) = bound(-12)?;
    let (end_ms, end_date) = bound(25)?;
    Ok(CalendarRange {
        start_ms,
        end_ms,
        start_date,
        end_date,
    })
}

/// One window refresh of the account (contract v15). Each page is staged before the next is
/// asked for, so a restart resumes from the saved page; the store applies every calendar and
/// publishes the cursors only when all pages are in. `Some`: the calendars were applied, but
/// a provider fault failed one of them; the account reports it.
async fn refresh(worker: &Worker, source: &dyn CalendarSource) -> Result<Option<Error>> {
    let account = worker.account;
    let existing = worker
        .db
        .call(move |db| db.store.calendar_checkpoint(account))
        .await?;
    let mut cp = match existing {
        Some(cp) => cp,
        None => {
            let range = window(worker.clock.now_ms())?;
            let mut sync = worker
                .db
                .call(move |db| db.store.begin_calendar_sync(account, range))
                .await?;
            sync.window = true;
            let calendars = source.calendars().await?;
            let updates = calendars
                .into_iter()
                .enumerate()
                .map(|(i, c)| {
                    let shade = if c.primary { 1 } else { 2 + (i % 2) as u8 };
                    CalendarUpdate::new(c, shade)
                })
                .collect();
            let cp = CalendarCheckpoint {
                restarted: false,
                published_cursor_expired: false,
                sync,
                updates,
                failed: Vec::new(),
                index: 0,
                revision: 0,
                continuation: None,
                seen: Default::default(),
            };
            let Some(cp) = save(worker, cp).await? else {
                return Ok(None);
            };
            cp
        }
    };
    // The first provider fault that failed a calendar in this run: the refresh reports it.
    let mut failure = None;
    while let Some(update) = cp.updates.get_mut(cp.index) {
        let remote = update.info.remote_id.clone();
        let published = if cp.restarted {
            None
        } else {
            cp.sync.cursor(&remote)
        };
        let cursor = cp.continuation.as_ref().or(published);
        let result = source.changes(&remote, cp.sync.range(), cursor).await;
        match result {
            // A page set that loops never ends. The provider is at fault and can recover, so it
            // is `Server`: the calendar keeps its rows and cursor, and the next refresh reads it
            // again from its cursor. The other calendars go on.
            Ok(page) if page.more && !cp.seen.insert(page.cursor.clone()) => {
                let error = Error::Server {
                    message: "A calendar repeated a page".into(),
                    retry_after: None,
                };
                log::warn!("A calendar waits for the next refresh: {error}");
                failure.get_or_insert(error);
                fail(&mut cp, remote);
            }
            Err(Error::CursorExpired(_)) if !cp.restarted && cursor.is_some() => {
                cp.published_cursor_expired = published.is_some() && cp.continuation.is_none();
                cp.restarted = true;
                *update = CalendarUpdate::new(update.info.clone(), update.shade);
                cp.continuation = None;
                cp.seen.clear();
            }
            Err(error @ (Error::Rejected(_) | Error::NotFound(_) | Error::CursorExpired(_))) => {
                log::warn!(
                    "account {}: a calendar failed to refresh: {error}",
                    account.0
                );
                fail(&mut cp, remote);
            }
            // A 5xx in the middle of a page set keeps the staged pages and the position of the
            // next page, as a timeout (`Offline`) does: the refresh stops, and the next one
            // resumes there and does not read the earlier pages again.
            Err(
                error @ Error::Server {
                    retry_after: None, ..
                },
            ) if cp.continuation.is_some() => return Err(error),
            // A provider fault on the first page of a set (a 5xx, a page it cannot read) fails
            // that calendar for this round, so a fault that lasts cannot hold back the others.
            // A rate limit (`Retry-After`) is the account's quota and an offline network is the
            // account's too: they stop the refresh.
            Err(
                error @ (Error::Server {
                    retry_after: None, ..
                }
                | Error::Parse(_)
                | Error::Invalid(_)),
            ) => {
                log::warn!("A calendar waits for the next refresh: {error}");
                failure.get_or_insert(error);
                fail(&mut cp, remote);
            }
            result => {
                let page = result?;
                if page.more {
                    cp.continuation = Some(page.cursor.clone());
                } else {
                    cp.restarted = false;
                    cp.published_cursor_expired = false;
                    cp.index += 1;
                    cp.continuation = None;
                    cp.seen.clear();
                }
                // In one page set a later page wins: an event cancelled on one page and live
                // on a later one (or the reverse) keeps its last state.
                let newer: HashSet<&ItemKey> = page
                    .items
                    .iter()
                    .map(|i| &i.key)
                    .chain(&page.removed)
                    .collect();
                update.removed.retain(|key| !newer.contains(key));
                update.items.retain(|item| !newer.contains(&item.key));
                update.add(page);
            }
        }
        cp.revision += 1;
        let Some(saved) = save(worker, cp).await? else {
            return Ok(None);
        };
        cp = saved;
    }
    // The provider events each calendar's backend could not read (the app no longer
    // counts them): one line per calendar. A calendar's name can be an address, so the line has
    // the count only.
    let skipped: Vec<usize> = cp
        .updates
        .iter()
        .map(|u| u.skipped)
        .filter(|&n| n > 0)
        .collect();
    if worker
        .db
        .call(move |db| {
            db.store
                .apply_calendar_refresh(&cp.sync, &cp.updates, &cp.failed)
        })
        .await?
    {
        for count in skipped {
            log::warn!("Skipped {count} unreadable events in a calendar");
        }
        let _ = worker.events.send(Event::CalendarChanged { account });
    }
    Ok(failure)
}

/// The current calendar fails this round: its staged pages go, its rows stay, and so does its
/// cursor, unless the provider refused that cursor (the next refresh then reads a snapshot).
fn fail(cp: &mut CalendarCheckpoint, remote_id: String) {
    cp.failed.push(FailedCalendar {
        remote_id,
        cursor_expired: cp.published_cursor_expired,
    });
    cp.updates.remove(cp.index);
    cp.continuation = None;
    cp.seen.clear();
    cp.restarted = false;
    cp.published_cursor_expired = false;
}

async fn save(worker: &Worker, cp: CalendarCheckpoint) -> Result<Option<CalendarCheckpoint>> {
    worker
        .db
        .call(move |db| Ok(db.store.save_calendar_checkpoint(&cp)?.then_some(cp)))
        .await
}

#[cfg(test)]
mod tests {
    use super::window;

    fn days(now: &str) -> (String, String, i64, i64) {
        let now: jiff::Timestamp = now.parse().unwrap();
        let w = window(now.as_millisecond()).unwrap();
        (w.start_date, w.end_date, w.start_ms, w.end_ms)
    }

    #[test]
    fn the_window_is_whole_months_one_year_back_and_two_ahead() {
        let (start, end, start_ms, end_ms) = days("2026-11-19T12:00:00Z");
        assert_eq!((start.as_str(), end.as_str()), ("2025-11-01", "2028-12-01"));
        let ms = |s: &str| s.parse::<jiff::Timestamp>().unwrap().as_millisecond();
        assert_eq!(
            (start_ms, end_ms),
            (ms("2025-11-01T00:00:00Z"), ms("2028-12-01T00:00:00Z"))
        );
        // Every day of a month gives the same window.
        assert_eq!(days("2026-11-01T00:00:00Z").0, "2025-11-01");
        assert_eq!(days("2026-11-30T23:59:59Z").1, "2028-12-01");
        assert_eq!(days("2024-02-29T08:00:00Z").0, "2023-02-01");
        assert_eq!(days("2026-12-31T23:00:00Z").1, "2029-01-01");
    }
}
