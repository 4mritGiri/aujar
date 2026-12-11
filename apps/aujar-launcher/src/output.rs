//! Printing daemon answers for people.

use aujar_core::{Health, Session};

pub fn print_health(health: &Health) {
    let session = match health.session {
        Session::X11 => "X11",
        Session::Wayland => "Wayland",
        Session::MacOs => "macOS",
        Session::Windows => "Windows",
        Session::Unknown => "Unknown",
    };

    println!(
        "Health(name={}, version={}, platform={}, session={})",
        health.name,
        health.version,
        health.platform.as_str(),
        session
    );
}

pub fn print_rename_response(plan: &aujar_rename::RenamePlan, applied: bool) {
    if applied {
        println!("Rename completed.");
    } else {
        println!("Rename preview:");
    }

    println!();

    for item in &plan.items {
        println!(
            "{:?}: {} -> {}",
            item.status,
            item.source.display(),
            item.target.display()
        );
    }

    println!();
    println!("Items: {}", plan.items.len());

    if plan.has_errors() {
        println!("Result: blocked by validation errors.");
    } else if applied {
        println!("Result: applied.");
    } else {
        println!("Result: ready to apply.");
        println!("Use --apply to execute the rename.");
    }
}
