use crate::state::{Command, Core, Event, State};
/// Shared typed tool boundary; no shell execution or network access.
pub struct AgentTools<'a> { core: &'a mut Core }
impl<'a> AgentTools<'a> {
    pub fn new(core: &'a mut Core) -> Self { Self { core } }
    pub fn inspect(&self) -> &State { self.core.state() }
    pub fn execute(&mut self, command: Command) -> Event { self.core.dispatch(command) }
}
