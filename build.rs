use std::{env, process::Command};

fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn checkout_version() -> Option<String> {
    // Ignore tags from a parent repository when building unpacked sources.
    if !git(&["rev-parse", "--show-prefix"])?.is_empty() {
        return None;
    }

    // Track both branch movement and tags added to an already built commit.
    for name in ["HEAD", "refs/heads", "refs/tags", "packed-refs"] {
        let path = git(&["rev-parse", "--git-path", name])?;
        if std::path::Path::new(&path).exists() {
            println!("cargo:rerun-if-changed={path}");
        }
    }
    let tag = git(&["describe", "--tags", "--exact-match", "--match", "v[0-9]*"])?;
    Some(tag[1..].to_owned())
}

fn main() {
    println!("cargo:rerun-if-env-changed=QUACKCTL_VERSION");
    let version = env::var("QUACKCTL_VERSION")
        .ok()
        .or_else(checkout_version)
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned());
    println!("cargo:rustc-env=QUACKCTL_VERSION={version}");
}
