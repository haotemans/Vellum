#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Workspace { #[default] Illustration, Comic, StyleLab, Assets }
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State { pub workspace: Workspace, pub revision: u64 }
#[derive(Clone, Copy, Debug)]
pub enum Command { SwitchWorkspace(Workspace) }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event { pub state: State }
#[derive(Default)]
pub struct Core { state: State, history: Vec<State> }
impl Core {
    pub fn state(&self) -> &State { &self.state }
    pub fn dispatch(&mut self, command: Command) -> Event {
        self.history.push(self.state.clone());
        match command { Command::SwitchWorkspace(w) => self.state.workspace = w }
        self.state.revision += 1;
        Event { state: self.state.clone() }
    }
    pub fn undo(&mut self) -> Option<Event> {
        let previous = self.history.pop()?;
        self.state.workspace = previous.workspace;
        self.state.revision += 1;
        Some(Event { state: self.state.clone() })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn undo_keeps_revision_monotonic() {
        let mut core = Core::default();
        core.dispatch(Command::SwitchWorkspace(Workspace::Comic));
        assert_eq!(core.undo().unwrap().state, State { workspace: Workspace::Illustration, revision: 2 });
    }
}
