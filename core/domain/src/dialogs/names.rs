use super::GameText;
use super::Tag;
use crate::ProvinceId;
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rename {
    Colony { province: ProvinceId, name: GameText },
    Subject { subject: Tag, name: GameText },
    Region { subject: Tag, name: GameText },
    Heir { name: GameText },
}

impl Rename {
    pub fn valid(&self) -> bool {
        let name = match self {
            Self::Colony { name, .. } | Self::Heir { name } => name,
            Self::Subject { subject, name } | Self::Region { subject, name } => {
                if !subject.valid() {
                    return false;
                }
                name
            }
        };
        !name.is_empty() && !name.as_bytes().contains(&0)
    }
}
