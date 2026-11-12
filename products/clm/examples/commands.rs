//! Print every command and question the contract editor's plugins bring, as the table kept in
//! `docs/commands.md`: `cargo run -q -p ed-product-clm --example commands > docs/commands.md`.
#![allow(clippy::unwrap_used, clippy::print_stdout, reason = "a tool run by hand")]

use std::collections::BTreeMap;

use ed_api::Registry;
use ed_product_clm::plugins;

fn main() {
    let registry = Registry::build(&plugins()).unwrap();
    let mut by_plugin: BTreeMap<String, (Vec<String>, Vec<String>)> = BTreeMap::new();
    for (name, owner) in registry.commands() {
        by_plugin.entry(owner.as_str().to_owned()).or_default().0.push(format!("`{}`", name.as_str()));
    }
    for (name, owner) in registry.questions() {
        by_plugin.entry(owner.as_str().to_owned()).or_default().1.push(format!("`{}`", name.as_str()));
    }
    println!("# Commands and questions\n");
    println!("Every command (`view.run(name, args)`, or `POST /v1/docs/<doc>/run`) and every question");
    println!("(`view.ask(name, args)`, or `POST …/ask`) of the contract editor, by the plugin that brings");
    println!("it. What each takes is written above its name's constant in `plugins/<plugin>/src/lib.rs`.");
    println!("This page is written by `cargo run -q -p ed-product-clm --example commands`.\n");
    println!("| Plugin | Commands | Questions |\n| --- | --- | --- |");
    for (plugin, (commands, questions)) in by_plugin {
        println!("| `{plugin}` | {} | {} |", commands.join(", "), questions.join(", "));
    }
}
