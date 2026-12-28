use crate::dialogs::formatting::Tip;
use crate::dialogs::outgoing::Action as DialogAction;

use crate::foreign::len;
use crate::foreign::rows;
use crate::foreign::GameText;
use crate::Tag;
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outgoing {
    Peace { sender: Tag, target: Tag },
    Declare { sender: Tag, target: Tag, title: GameText },
    Confirm { action: DialogAction, template: &'static [u8] },
}

impl Outgoing {
    pub fn variable_bytes(&self) -> usize {
        match self {
            Self::Declare { title, .. } => len(title),
            Self::Confirm { action, .. } => action.variable_bytes(),
            Self::Peace { .. } => 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub category: Option<u32>,
    pub caption: GameText,
    pub sprite: GameText,
    pub enabled: bool,
    pub allowed: bool,
    pub button: Tip,
    pub diplomat: Option<Tip>,
    pub casus_belli: Option<Tip>,
    pub acceptance: Option<(bool, Tip)>,
    pub outgoing: Outgoing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub token: u32,
    pub caption: GameText,
    pub sprite: GameText,
    pub expanded: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Actions {
    pub groups: Box<[Group]>,
    pub entries: Box<[Entry]>,
}

impl Actions {
    pub fn bytes(&self) -> usize {
        rows(&self.groups, |g| len(&g.caption) + len(&g.sprite))
            + rows(&self.entries, |e| {
                len(&e.caption)
                    + len(&e.sprite)
                    + e.button.bytes()
                    + e.diplomat.as_ref().map_or(0, Tip::bytes)
                    + e.casus_belli.as_ref().map_or(0, Tip::bytes)
                    + e.acceptance.as_ref().map_or(0, |(_, tip)| tip.bytes())
                    + match &e.outgoing {
                        Outgoing::Declare { title, .. } => len(title),
                        Outgoing::Confirm { action, .. } => action.variable_bytes(),
                        _ => 0,
                    }
            })
    }
}
