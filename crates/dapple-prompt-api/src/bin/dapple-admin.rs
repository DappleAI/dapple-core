//! Operator commands that run against the database directly, not over HTTP.
//!
//! ```text
//! dapple-admin migrate
//! dapple-admin create-token --email <EMAIL> [--user-name <NAME>]
//!                           [--token-name <NAME>] [--expires-in-secs <N>]
//! dapple-admin openapi
//! ```
//!
//! `migrate` applies any pending migrations from `crates/dapple-data/migrations`,
//! which are compiled into the binary. It records them in the same
//! `_sqlx_migrations` table that `sqlx migrate run` uses, so the two are
//! interchangeable on one database. The Docker quick start uses it so that the
//! stack needs no `sqlx-cli`.
//!
//! `create-token` finds the user with that email (creating it on a fresh
//! database), mints a `dpl_` API token for them, and prints ONLY the token on
//! stdout, so `export DAPPLE_TOKEN=$(dapple-admin create-token ...)` works.
//! Everything else goes to stderr.
//!
//! `openapi` prints the API's OpenAPI document as JSON on stdout: the same
//! document a running server serves at `/api.json`. It needs no database, so
//! CI uses it to publish the API reference.
//!
//! `migrate` and `create-token` connect with `DAPPLE_PROMPT_DATABASE_URL`, falling back to
//! `DATABASE_URL`. Needing database credentials is the safety boundary: there
//! is no HTTP route behind this, so it cannot mint tokens for an
//! unauthenticated caller of a running server.
//!
//! Exit codes: 0 = success; 1 = runtime failure; 2 = usage error.

use std::process::ExitCode;

use dapple_data::DbPool;
use dapple_prompt_api::bootstrap::{
    BootstrapError, BootstrapTokenRequest, DEFAULT_TOKEN_NAME, create_bootstrap_token,
};
use sqlx::postgres::PgPoolOptions;

const USAGE: &str = "\
usage: dapple-admin migrate
       dapple-admin create-token --email <EMAIL> [options]
       dapple-admin openapi

migrate: apply any pending database migrations.

openapi: print the API's OpenAPI document as JSON. Needs no database.

create-token: create (or reuse) the user with EMAIL and print a new dpl_ API token for them.
Only the token is printed on stdout.

create-token options:
  --email <EMAIL>          user to create or reuse (required)
  --user-name <NAME>       display name, used only when the user is created
  --token-name <NAME>      label for the token (default: bootstrap)
  --expires-in-secs <N>    token lifetime in seconds (default: never expires)

environment (migrate and create-token):
  DAPPLE_PROMPT_DATABASE_URL, or DATABASE_URL if that is unset";

fn usage_error(msg: &str) -> ExitCode {
    eprintln!("error: {msg}\n\n{USAGE}");
    ExitCode::from(2)
}

/// Parse `create-token` flags. Accepts `--flag value` and `--flag=value`.
fn parse_create_token(args: &[String]) -> Result<BootstrapTokenRequest, String> {
    let mut email = None;
    let mut user_name = None;
    let mut token_name = None;
    let mut expires_in_secs = None;

    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        let (flag, inline) = match arg.split_once('=') {
            Some((f, v)) if f.starts_with("--") => (f, Some(v.to_string())),
            _ => (arg.as_str(), None),
        };
        let mut value = || {
            inline
                .clone()
                .or_else(|| iter.next().cloned())
                .ok_or_else(|| format!("{flag} needs a value"))
        };
        match flag {
            "--email" => email = Some(value()?),
            "--user-name" => user_name = Some(value()?),
            "--token-name" => token_name = Some(value()?),
            "--expires-in-secs" => {
                let raw = value()?;
                expires_in_secs = Some(
                    raw.parse::<u64>()
                        .map_err(|_| format!("--expires-in-secs: '{raw}' is not a number"))?,
                );
            }
            other => return Err(format!("unknown argument '{other}'")),
        }
    }

    Ok(BootstrapTokenRequest {
        email: email.ok_or("--email is required")?,
        user_name,
        token_name: token_name.unwrap_or_else(|| DEFAULT_TOKEN_NAME.to_string()),
        expires_in_secs,
    })
}

/// The migrations in `crates/dapple-data/migrations`, embedded at compile time.
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../dapple-data/migrations");

enum Command {
    Migrate,
    CreateToken(BootstrapTokenRequest),
}

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = match args.split_first() {
        Some((cmd, rest)) if cmd == "create-token" => match parse_create_token(rest) {
            Ok(req) => Command::CreateToken(req),
            Err(e) => return usage_error(&e),
        },
        Some((cmd, rest)) if cmd == "migrate" => match rest.first() {
            Some(extra) => {
                return usage_error(&format!("migrate takes no arguments, got '{extra}'"));
            }
            None => Command::Migrate,
        },
        Some((cmd, rest)) if cmd == "openapi" => {
            if let Some(extra) = rest.first() {
                return usage_error(&format!("openapi takes no arguments, got '{extra}'"));
            }
            return print_openapi();
        }
        Some((cmd, _)) if cmd == "-h" || cmd == "--help" || cmd == "help" => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Some((cmd, _)) => return usage_error(&format!("unknown command '{cmd}'")),
        None => return usage_error("missing command"),
    };

    dapple_data::load_env();
    let Some(database_url) = std::env::var("DAPPLE_PROMPT_DATABASE_URL")
        .ok()
        .or_else(|| std::env::var("DATABASE_URL").ok())
        .filter(|u| !u.is_empty())
    else {
        eprintln!("error: set DAPPLE_PROMPT_DATABASE_URL (or DATABASE_URL)");
        return ExitCode::FAILURE;
    };

    let pool = match PgPoolOptions::new()
        .max_connections(1)
        .connect(&database_url)
        .await
    {
        Ok(pool) => DbPool::from_pool(pool),
        Err(e) => {
            eprintln!("error: could not connect to the database: {e}");
            return ExitCode::FAILURE;
        }
    };

    let req = match command {
        Command::Migrate => return migrate(&pool).await,
        Command::CreateToken(req) => req,
    };

    let email = req.email.clone();
    match create_bootstrap_token(&pool, req).await {
        Ok(minted) => {
            let r = &minted.record;
            eprintln!(
                "{} user {} ({email}); created token '{}' ({}), {}.",
                if r.user_created { "created" } else { "reused" },
                r.user_id,
                r.name,
                r.token_prefix,
                match r.expires_at {
                    Some(t) => format!("expires {t}"),
                    None => "never expires".to_string(),
                },
            );
            eprintln!("The token below is shown once; store it now.");
            println!("{}", minted.token);
            ExitCode::SUCCESS
        }
        Err(BootstrapError::Invalid(msg)) => usage_error(&msg),
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

async fn migrate(pool: &DbPool) -> ExitCode {
    match MIGRATOR.run(pool.get_pool()).await {
        Ok(()) => {
            eprintln!(
                "database is up to date ({} migrations).",
                MIGRATOR.iter().count()
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: migration failed: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Print the OpenAPI document. Built from the route types alone, so no
/// database or running server is needed.
fn print_openapi() -> ExitCode {
    let spec = dapple_prompt_api::build_openapi_spec();
    match serde_json::to_string_pretty(&spec) {
        Ok(json) => {
            println!("{json}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: could not serialize the OpenAPI document: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_flags_in_both_forms() {
        let req = parse_create_token(&args(&[
            "--email",
            "me@example.com",
            "--user-name=Example User",
            "--token-name",
            "quickstart",
            "--expires-in-secs=3600",
        ]))
        .unwrap();
        assert_eq!(req.email, "me@example.com");
        assert_eq!(req.user_name.as_deref(), Some("Example User"));
        assert_eq!(req.token_name, "quickstart");
        assert_eq!(req.expires_in_secs, Some(3600));
    }

    #[test]
    fn defaults_and_errors() {
        let req = parse_create_token(&args(&["--email", "a@b.c"])).unwrap();
        assert_eq!(req.token_name, DEFAULT_TOKEN_NAME);
        assert_eq!(req.expires_in_secs, None);

        assert!(parse_create_token(&args(&[])).is_err());
        assert!(parse_create_token(&args(&["--email"])).is_err());
        assert!(parse_create_token(&args(&["--email", "a@b.c", "--bogus"])).is_err());
        assert!(parse_create_token(&args(&["--email=a@b.c", "--expires-in-secs", "x"])).is_err());
    }
}
