//! Thread wire contracts. Feedback for a worker is a thread: on the
//! worker, on a file, or on lines of one. You and the agent say things in
//! it (`thread_say`) and close it (`thread_close`); which of you is the
//! caller. The agent's calls come through nit's MCP tools.

mod author;
pub mod close;
pub mod comment;
pub mod escalate;
pub mod get;
pub mod inbox;
mod info;
pub mod ls;
mod outcome;
pub mod say;
pub mod seen;
mod source;
mod state;

pub use author::{Author, AuthorParseError};
pub use close::ThreadClose;
pub use comment::ThreadComment;
pub use escalate::ThreadEscalate;
pub use get::ThreadGet;
pub use inbox::{Inbox, InboxOutput};
pub use info::{EventInfo, Lines, MessageInfo, ThreadInfo};
pub use ls::{ThreadLs, ThreadLsOutput};
pub use outcome::{Outcome, OutcomeParseError};
pub use say::ThreadSay;
pub use seen::ThreadSeen;
pub use source::{Source, SourceParseError};
pub use state::{ThreadState, ThreadStateParseError};
