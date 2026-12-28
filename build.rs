//! Sets `cfg(database_url)` so the Postgres tests are `#[ignore]`d only when
//! `DATABASE_URL` is unset.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=DATABASE_URL");
    println!("cargo::rustc-check-cfg=cfg(database_url)");
    if std::env::var_os("DATABASE_URL").is_some_and(|url| !url.is_empty()) {
        println!("cargo::rustc-cfg=database_url");
    }
}
