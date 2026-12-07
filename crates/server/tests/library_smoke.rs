//! Smoke test proving the server crate is usable as a library from
//! integration tests (it used to be a binary-only crate).

use purelegacy_server::server::player::crafting::RECIPES;
use purelegacy_server::server::player::creative_items;

#[test]
fn reference_tables_are_available_through_the_library() {
    let creative = creative_items();
    assert!(creative.len() > 700, "creative list: {}", creative.len());
    assert!(creative.iter().all(|item| !item.is_air()));
    assert!(!RECIPES.is_empty(), "crafting table must not be empty");
}
