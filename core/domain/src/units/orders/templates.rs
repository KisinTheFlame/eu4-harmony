use super::*;
impl Command {
    pub fn is_template(&self) -> bool {
        matches!(self.action, Action::Template { .. })
    }
}
