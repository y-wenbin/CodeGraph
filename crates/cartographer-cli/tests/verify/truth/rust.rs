use crate::truth::*;

#[test]
fn modules_paths_and_grouped_uses() {
    check(&[
        ("src/lib.rs", "pub mod cart;\npub mod price;\npub mod util;\n\npub fn save() {}\n"),
        ("src/cart/mod.rs", "mod line;\nuse crate::price::{self, total, tax as levy};\nuse super::save;\n\npub fn run() {\n    total(); // @@ total => src/price.rs::total\n    price::tax(); // @@ tax => src/price.rs::tax\n    save(); // @@ save => src/lib.rs::save\n    line::add_line(); // @@ add_line => src/cart/line.rs::add_line\n    crate::price::total(); // @@ total => src/price.rs::total\n}\n"),
        ("src/cart/line.rs", "use super::run;\nuse crate::util::*;\n\npub fn add_line() {\n    run(); // @@ run => src/cart/mod.rs::run\n    tally(); // @@ tally => src/util.rs::tally\n}\n"),
        ("src/price.rs", "pub fn total() {}\npub fn tax() {}\n"),
        ("src/util.rs", "pub fn tally() {}\n"),
    ]);
}

#[test]
fn methods_associated_functions_and_traits() {
    check(&[("src/lib.rs", "pub struct Cart;\npub struct Order;\npub trait Save {\n    fn save(&self);\n    fn twice(&self) {\n        self.save(); // @@ save => ::Save::save\n    }\n}\nimpl Cart {\n    pub fn new() -> Self { Cart }\n    pub fn add(&self) {}\n    pub fn run(&self) {\n        self.add(); // @@ add => ::Cart::add\n        Self::new(); // @@ new => ::Cart::new\n    }\n}\nimpl Order {\n    pub fn new() -> Self { Order }\n    pub fn add(&self) {}\n}\nimpl Save for Cart { // @@ extends => ::Save\n    fn save(&self) {\n        self.add(); // @@ add => ::Cart::add\n    }\n}\npub fn run(o: &Order) {\n    o.add(); // @@ add => ::Order::add\n    let c = Cart::new(); // @@ new => ::Cart::new\n    c.add(); // @@ add => ::Cart::add\n}\n")]);
}

#[test]
fn a_generic_type_has_its_methods() {
    check(&[("src/lib.rs", "pub struct Stack<T>(T);\nimpl<T> Stack<T> {\n    pub fn put(&self) {}\n}\npub fn run(s: &mut Stack<u8>) {\n    s.put(); // @@ put => ::Stack::put\n}\n")]);
}

#[test]
fn a_call_with_type_arguments_is_not_dropped() {
    check(&[("src/lib.rs", "pub fn load<T>() {}\npub struct Cart;\nimpl Cart {\n    pub fn read<T>(&self) {}\n}\npub fn run(c: &Cart) {\n    load::<Cart>(); // @@ load -> ::load\n    c.read::<u8>(); // @@ read -> ::Cart::read\n}\n")]);
}

#[test]
fn nested_calls_in_a_macro_are_not_dropped() {
    check(&[("src/lib.rs", "pub fn price() -> i64 { 1 }\npub fn total(x: i64) -> i64 { x }\npub fn run() {\n    println!(\"{}\", total(1)); // @@ total => ::total\n    println!(\"{}\", total(price())); // @@ total => ::total; price -> ::price\n    println!(\"{:?}\", [price()]); // @@ price -> ::price\n}\n")]);
}

#[test]
fn a_call_in_a_macro_keeps_its_whole_receiver() {
    check(&[("src/lib.rs", "pub mod fs;\n\npub fn run() {\n    println!(\"{:?}\", std::fs::canonicalize(\".\")); // @@ canonicalize -> -\n}\n"), ("src/fs.rs", "pub fn canonicalize() {}\n")]);
}

#[test]
fn a_field_in_a_macro_goes_by_its_type() {
    check(&[("src/lib.rs", "pub struct Cart;\nimpl Cart {\n    pub fn total(&self) {}\n}\npub struct Basket;\nimpl Basket {\n    pub fn total(&self) {}\n}\npub struct Shop {\n    cart: Basket,\n}\nimpl Shop {\n    pub fn run(&self) {\n        println!(\"{:?}\", self.cart.total()); // @@ total -> ::Basket::total\n    }\n}\n")]);
}

#[test]
fn a_field_goes_by_its_type_and_not_by_its_name() {
    check(&[("src/lib.rs", "pub struct Cart;\nimpl Cart {\n    pub fn total(&self) {}\n}\npub struct Basket;\nimpl Basket {\n    pub fn total(&self) {}\n}\npub struct Shop {\n    cart: Basket,\n}\nimpl Shop {\n    pub fn run(&self) {\n        self.cart.total(); // @@ total -> ::Basket::total\n    }\n}\n")]);
}

#[test]
fn an_associated_function_can_return_another_type() {
    check(&[("src/lib.rs", "pub struct Receipt;\nimpl Receipt {\n    pub fn show(&self) {}\n}\npub struct Cart;\nimpl Cart {\n    pub fn pay() -> Receipt { Receipt }\n    pub fn show(&self) {}\n}\npub fn run() {\n    let r = Cart::pay(); // @@ pay => ::Cart::pay\n    r.show(); // @@ show -> ::Receipt::show\n}\n")]);
}

#[test]
fn a_clone_of_an_arc_is_not_the_clone_of_its_content() {
    check(&[("src/lib.rs", "use std::sync::Arc;\npub struct Cart;\nimpl Clone for Cart {\n    fn clone(&self) -> Self { Cart }\n}\npub fn run(c: Arc<Cart>) {\n    c.clone(); // @@ clone -> -\n}\n")]);
}

#[test]
fn an_inline_module_does_not_see_the_functions_around_it() {
    check(&[("src/lib.rs", "pub mod other;\n\npub fn save() {}\n\npub mod inner {\n    use crate::other::save;\n    pub fn run() {\n        save(); // @@ save -> src/other.rs::save\n    }\n}\n"), ("src/other.rs", "pub fn save() {}\n")]);
}

#[test]
fn a_use_in_a_function_hides_the_function_of_the_file() {
    check(&[("src/lib.rs", "pub mod other;\n\npub fn save() {}\n\npub fn run() {\n    use crate::other::save;\n    save(); // @@ save -> src/other.rs::save\n}\n"), ("src/other.rs", "pub fn save() {}\n")]);
}

#[test]
fn a_test_module_sees_its_file_through_super() {
    check(&[("src/cart.rs", "pub fn total() {}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n    #[test]\n    fn adds() {\n        total(); // @@ total => ::total\n    }\n}\n"), ("src/lib.rs", "pub mod cart;\n")]);
}

#[test]
fn a_binary_beside_a_library_is_its_own_crate() {
    check(&[
        ("src/lib.rs", "pub mod util;\n"),
        ("src/util.rs", "pub fn save() {}\n"),
        ("src/bin/tool/main.rs", "mod util;\nuse crate::util::save;\nfn run() {\n    save(); // @@ save => src/bin/tool/util.rs::save\n}\n"),
        ("src/bin/tool/util.rs", "pub fn save() {}\n"),
    ]);
}

#[test]
fn a_single_file_binary_is_its_own_crate() {
    check(&[("src/lib.rs", "pub fn save() {}\n"), ("src/bin/tool.rs", "mod args {\n    pub fn run() {\n        crate::save(); // @@ save -> src/bin/tool.rs::save\n    }\n}\nfn save() {}\n")]);
}

#[test]
fn two_types_of_one_name_in_two_modules() {
    check(&[("src/lib.rs", "pub mod a {\n    pub struct Cart;\n    impl Cart {\n        pub fn save(&self) {}\n        pub fn run(&self) {\n            self.save(); // @@ save => ::a::Cart::save\n        }\n    }\n}\npub mod b {\n    pub struct Cart;\n    impl Cart {\n        pub fn save(&self) {}\n    }\n}\n")]);
}

#[test]
fn a_call_under_an_alias_is_not_dropped() {
    check(&[("src/lib.rs", "pub mod a;\nuse a::save as persist;\npub fn run() {\n    persist(); // @@ persist -> src/a.rs::save\n}\n"), ("src/a.rs", "pub fn save() {}\n")]);
}

#[test]
fn a_variable_name_is_no_proof_of_its_type() {
    check(&[("src/lib.rs", "pub struct Cart;\nimpl Cart {\n    pub fn save(&self) {}\n}\npub fn run() {\n    let cart = other::basket();\n    cart.save(); // @@ save -> -\n}\n")]);
}

#[test]
fn two_traits_with_one_method_are_ambiguous() {
    check(&[("src/lib.rs", "pub struct Cart;\npub trait A {\n    fn save(&self);\n}\npub trait B {\n    fn save(&self);\n}\nimpl A for Cart { // @@ extends => ::A\n    fn save(&self) {}\n}\nimpl B for Cart { // @@ extends => ::B\n    fn save(&self) {}\n}\npub fn run(c: &Cart) {\n    A::save(c); // @@ save => ::A::save\n    B::save(c); // @@ save => ::B::save\n    c.save(); // @@ save -> ::Cart::save\n}\n")]);
}

#[test]
fn a_type_argument_is_not_a_parent() {
    check(&[("src/lib.rs", "pub struct Cart;\npub struct Wrap;\nimpl From<Cart> for Wrap {\n    fn from(_: Cart) -> Self { Wrap }\n}\n")]);
}

#[test]
fn patterns_and_closures_hide_functions() {
    check(&[("src/lib.rs", "pub fn save() {}\npub fn run(x: Option<fn()>, xs: Vec<fn()>) {\n    if let Some(save) = x {\n        save(); // @@ save -> -\n    }\n    save(); // @@ save => ::save\n    for save in &xs {\n        save(); // @@ save -> -\n    }\n    xs.iter().for_each(|save| save()); // @@ save -> -\n    match x {\n        Some(save) => save(), // @@ save -> -\n        None => save(), // @@ save => ::save\n    }\n    let Some(save) = x else { return save() }; // @@ save => ::save\n    save(); // @@ save -> -\n}\n")]);
}

#[test]
fn rattle_is_linked_like_rust() {
    check(&[("src/lib.rt", "pub struct Cart;\nimpl Cart {\n    pub fn save(&self) requires { true } {}\n}\npub fn total() {}\npub fn run(c: &Cart) {\n    c.save(); // @@ save => ::Cart::save\n    total(); // @@ total => ::total\n}\n")]);
}

#[test]
fn a_path_with_type_arguments_in_a_macro_keeps_its_type() {
    check(&[("src/lib.rs", "pub struct Device;\nimpl Device {\n    pub fn new() -> Self { Device }\n}\npub fn run() {\n    let d = Device::new(); // @@ new => ::Device::new\n    assert_eq!(1, Vec::<String>::new().len()); // @@ new -> -\n}\n")]);
}
