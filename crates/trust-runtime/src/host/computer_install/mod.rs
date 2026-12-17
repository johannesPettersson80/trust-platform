//! Installing truST's runtime on a Linux computer over SSH, and updating and removing it
//! (specification 34 TARGET-11).
//!
//! What the install decides, without a connection:
//! - [`target`](crate::computer_install::target): the computer and the runtime a command names;
//! - [`facts`](crate::computer_install::facts): what it reads of a computer, and how it judges it;
//! - [`files`](crate::computer_install::files): the files it writes there;
//! - [`plan`](crate::computer_install::plan): the commands it runs there;
//! - [`known_hosts`](crate::computer_install::known_hosts): truST's own known-hosts file;
//! - [`events`](crate::computer_install::events): the JSON lines the panel reads and answers.
//!
//! How it acts:
//! - [`remote`](crate::computer_install::remote): the connection, as the steps see it;
//! - [`ssh`](crate::computer_install::ssh): the SSH client that implements that connection, and
//!   truST's own key;
//! - [`root`](crate::computer_install::root): root rights on the computer;
//! - [`package`](crate::computer_install::package): the runtime package it sends;
//! - [`interaction`](crate::computer_install::interaction): the person or panel it reports to;
//! - [`flow`](crate::computer_install::flow): the steps of an install, an update and a removal;
//! - [`system`](crate::computer_install::system): the tools of this computer that the steps use.

pub mod events;
pub mod facts;
pub mod files;
pub mod flow;
pub mod interaction;
pub mod known_hosts;
pub mod package;
pub mod plan;
pub mod remote;
pub mod root;
pub mod ssh;
pub mod system;
pub mod target;
