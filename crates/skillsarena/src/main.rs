//! `skillsarena`: an arena for agent skills.
//!
//! Run it on your laptop (`skillsarena serve`), run challenges from the
//! terminal (`skillsarena challenge run`), or point it at your company's arena
//! (`skillsarena login --url …`, `skillsarena publish`).

mod client;
mod commands;
mod ui;

use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "skillsarena",
    version,
    about = "An arena for agent skills: practise, compete and publish SKILL.md skills",
    long_about = "An arena for agent skills. Write SKILL.md skills against real tasks, climb the ladder, \
                  go head-to-head, and publish skills under your own name. Runs on your laptop with no \
                  account, or on your company's own server with SSO.",
    after_help = "Docs: https://skillsarena.agentskillspro.com/docs/"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Start the arena: web app, API and run queue in one process
    Serve(commands::serve::Args),
    /// Work with challenges: list, validate, scaffold, run one locally
    #[command(subcommand)]
    Challenge(commands::challenge::Cmd),
    /// Check a skill: will it load, how good is its description, how many tokens
    Lint {
        /// A SKILL.md, or a folder containing one
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Also check it against a challenge's token budget
        #[arg(long)]
        challenge: Option<String>,
        #[arg(long)]
        json: bool,
    },

    /// Log in to an arena (or AgentSkillsPro with --asp)
    #[command(next_help_heading = "Account")]
    Login(commands::account::LoginArgs),
    /// Log out (and revoke the key `login` created)
    Logout(commands::account::LogoutArgs),
    /// Who you're logged in as
    Whoami {
        #[arg(long, env = "SKILLSARENA_URL")]
        url: Option<String>,
        /// Your AgentSkillsPro account instead
        #[arg(long, conflicts_with = "url")]
        asp: bool,
    },
    /// Publish a skill under your account (or to AgentSkillsPro with --to agentskillspro)
    Publish(commands::publish::Args),
    /// Install a published skill into .claude/skills/
    Install(commands::install::Args),

    /// Administer a server directly (break-glass; reads the server's config)
    #[command(subcommand)]
    Admin(commands::admin::Cmd),
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Serve(a) => commands::serve::run(a).await,
        Command::Challenge(c) => commands::challenge::run(c).await,
        Command::Lint {
            path,
            challenge,
            json,
        } => commands::lint::run(path, challenge, json),
        Command::Login(a) => commands::account::login(a).await,
        Command::Logout(a) => commands::account::logout(a).await,
        Command::Whoami { url, asp } => commands::account::whoami(url, asp).await,
        Command::Publish(a) => commands::publish::run(a).await,
        Command::Install(a) => commands::install::run(a).await,
        Command::Admin(c) => commands::admin::run(c).await,
    };
    match result {
        Ok(code) => code,
        Err(e) => {
            ui::error(&format!("{e:#}"));
            ExitCode::from(2)
        }
    }
}
