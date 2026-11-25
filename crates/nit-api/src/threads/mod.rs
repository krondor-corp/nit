//! Thread wire contracts. Feedback for a worker is a thread: on the
//! worker, on a file, or on lines of one. You start and follow them up;
//! the agent reads and answers them through nit's MCP tools.

mod author;
pub mod close;
pub mod comment;
pub mod escalate;
pub mod follow_up;
pub mod get;
pub mod ignore;
pub mod inbox;
mod info;
pub mod ls;
mod outcome;
pub mod read;
pub mod reply;
pub mod resolve;
mod state;

pub use author::{Author, AuthorParseError};
pub use close::ThreadClose;
pub use comment::ThreadComment;
pub use escalate::ThreadEscalate;
pub use follow_up::ThreadFollowUp;
pub use get::ThreadGet;
pub use ignore::ThreadIgnore;
pub use inbox::{Inbox, InboxOutput};
pub use info::{Lines, MessageInfo, ThreadInfo};
pub use ls::{ThreadLs, ThreadLsOutput};
pub use outcome::{Outcome, OutcomeParseError};
pub use read::ThreadRead;
pub use reply::ThreadReply;
pub use resolve::ThreadResolve;
pub use state::{ThreadState, ThreadStateParseError};
