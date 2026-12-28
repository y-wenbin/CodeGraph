//! C and C++
use crate::truth::*;

#[test]
fn c_headers_and_static_functions() {
    check(&[
        ("a.h", "void save(void);\n"),
        ("a.c", "#include \"a.h\"\nstatic void help(void) {}\nvoid save(void) {\n  help(); // @@ help => ::help\n}\n"),
        ("b.c", "#include \"a.h\"\nstatic void help(void) {}\nvoid run(void) {\n  help(); // @@ help => ::help\n  save(); // @@ save -> a.c::save\n}\n"),
    ]);
}

#[test]
fn c_a_static_function_of_another_file_is_not_linked() {
    check(&[("a.c", "static void help(void) {}\nvoid x(void) {\n  help(); // @@ help => ::help\n}\n"), ("b.c", "void run(void) {\n  help(); // @@ help -> -\n}\n")]);
}

#[test]
fn c_a_function_pointer_hides_a_function() {
    check(&[("a.c", "void save(void) {}\nvoid run(void (*save)(void)) {\n  save(); // @@ save -> -\n}\nvoid other(void) {\n  void (*save)(void) = 0;\n  save(); // @@ save -> -\n}\n")]);
}

#[test]
fn cpp_methods_defined_outside_of_the_class() {
    check(&[
        ("cart.hpp", "#pragma once\nnamespace shop {\nclass Cart {\npublic:\n  void save();\n  void load();\n};\n}\n"),
        ("cart.cpp", "#include \"cart.hpp\"\nnamespace shop {\nvoid Cart::save() {\n  load(); // @@ load => ::shop::Cart::load\n  this->load(); // @@ load => ::shop::Cart::load\n}\nvoid Cart::load() {}\n}\n"),
        ("run.cpp", "#include \"cart.hpp\"\nvoid run(shop::Cart* c) {\n  c->save(); // @@ save => cart.cpp::shop::Cart::save\n}\n"),
    ]);
}

#[test]
fn cpp_two_namespaces_with_one_function() {
    check(&[("a.cpp", "namespace one {\nvoid save() {}\nvoid run() {\n  save(); // @@ save => ::one::save\n}\n}\nnamespace two {\nvoid save() {}\n}\nvoid run() {\n  two::save(); // @@ save -> ::two::save\n}\n")]);
}

#[test]
fn cpp_a_member_behind_an_arrow_is_not_dropped() {
    check(&[("a.cpp", "class Cart {\npublic:\n  void save() {}\n};\nstruct Shop {\n  Cart* cart;\n};\nvoid run(Shop shop) {\n  shop.cart->save(); // @@ save -> ::Cart::save\n}\n")]);
}

#[test]
fn cpp_a_template_argument_with_a_namespace_is_not_the_function() {
    check(&[("a.cpp", "namespace shop {\nclass Cart {};\n}\ntemplate <typename T>\nT load() { return T(); }\nvoid run() {\n  load<shop::Cart>(); // @@ load -> ::load\n}\n")]);
}

#[test]
fn cpp_a_template_argument_is_not_a_parent() {
    check(&[("a.cpp", "class Cart {\npublic:\n  void save() {}\n};\ntemplate <typename T>\nclass Repo {\npublic:\n  void load() {}\n};\nclass CartRepo : public Repo<Cart> { // @@ extends => ::Repo\n  void run() {\n    load(); // @@ load => ::Repo::load\n  }\n};\n")]);
}

#[test]
fn cpp_a_field_goes_by_its_type() {
    check(&[("a.cpp", "class Cart {\npublic:\n  void save() {}\n};\nclass Basket {\npublic:\n  void save() {}\n};\nclass Shop {\n  Basket cart;\n  void run() {\n    cart.save(); // @@ save -> ::Basket::save\n  }\n};\n")]);
}

#[test]
fn cpp_overloads_are_ambiguous() {
    check(&[("a.cpp", "void save(int a) {}\nvoid save(char* a) {}\nvoid run() {\n  save(1); // @@ save -> ::save\n}\n")]);
}

#[test]
fn cpp_a_lambda_hides_a_function() {
    check(&[("a.cpp", "void save() {}\nvoid run() {\n  auto save = [] {};\n  save(); // @@ save -> -\n}\n")]);
}

#[test]
fn c_a_header_of_the_system_is_not_a_file_of_the_project() {
    assert_eq!(certain_imports(&[("src/util/time.h", "void tick(void);\n"), ("src/a.c", "#include <time.h>\n")]), [""; 0]);
}
