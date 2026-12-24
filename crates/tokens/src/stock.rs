//! The stock themes: popular color schemes as Hyperbox themes (`data/themes/`). Each file holds the
//! scheme's own ground and signature accent for its dark and light flavor; the engine makes the
//! rest, so every stock theme keeps Hyperbox's steps and passes the audit.

use crate::Error;
use crate::theme::{self, Theme};

/// A stock theme: its id, the names of its dark and light flavors, and its file.
pub struct Stock {
    pub id: &'static str,
    pub flavors: &'static str,
    file: &'static str,
}

macro_rules! stock {
    ($id:literal, $flavors:literal) => {
        Stock {
            id: $id,
            flavors: $flavors,
            file: include_str!(concat!("../data/themes/", $id, ".hyperbox-theme")),
        }
    };
}

/// Every stock theme, in the order the picker shows them.
pub const ALL: [Stock; 10] = [
    stock!("catppuccin", "Mocha · Latte"),
    stock!("nord", "Polar Night · Snow Storm"),
    stock!("gruvbox", "Dark · Light"),
    stock!("dracula", "Dracula · Alucard"),
    stock!("solarized", "Dark · Light"),
    stock!("tokyo-night", "Night · Day"),
    stock!("rose-pine", "Main · Dawn"),
    stock!("one", "One Dark · One Light"),
    stock!("everforest", "Dark · Light"),
    stock!("kanagawa", "Wave · Lotus"),
];

impl Stock {
    pub fn theme(&self) -> Result<Theme, Error> {
        theme::read(self.file, &[]).map(|(t, _)| t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::{CODE, Palette};
    use crate::system::Scheme;
    use crate::theme::make;

    /// Every stock theme reads, has both flavors, and passes the audit in both versions.
    #[test]
    fn stock_themes_pass_the_audit() {
        let t = crate::bundled();
        for s in &ALL {
            let theme = s.theme().unwrap();
            assert!(theme.dark.is_some() && theme.light.is_some(), "{}", s.id);
            for scheme in Scheme::ALL {
                let made = make(&t, scheme, &theme.seed(scheme)).unwrap();
                assert!(
                    made.fails.is_empty(),
                    "{} {scheme:?}: {:?}",
                    s.id,
                    made.fails
                );
            }
        }
    }

    /// Every stock theme shows raw mail in its scheme's own syntax hues: only the lightness moves,
    /// to reach AAA.
    #[test]
    fn stock_themes_keep_their_own_code_hues() {
        let t = crate::bundled();
        for s in &ALL {
            let theme = s.theme().unwrap();
            for scheme in Scheme::ALL {
                let seed = theme.seed(scheme);
                let colors = make(&t, scheme, &seed).unwrap().colors;
                for (token, own) in CODE.iter().zip(seed.code.expect(s.id)) {
                    let turn = Palette(&colors).get(token).unwrap().h - own.h;
                    let turn = (turn + 180.0).rem_euclid(360.0) - 180.0;
                    assert!(turn.abs() < 1.0, "{} {scheme:?} {token}: {turn}", s.id);
                }
            }
        }
    }
}
