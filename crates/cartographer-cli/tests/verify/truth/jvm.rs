use crate::truth::*;

#[test]
fn java_types_inheritance_and_inner_classes() {
    check(&[
        ("src/a/Base.java", "package a;\npublic class Base {\n  protected void load() {}\n}\n"),
        ("src/a/Cart.java", "package a;\npublic class Cart extends Base { // @@ extends -> src/a/Base.java::Base\n  public void save() {}\n  void run() {\n    save(); // @@ save => ::Cart::save\n    this.save(); // @@ save => ::Cart::save\n    load(); // @@ load -> src/a/Base.java::Base::load\n  }\n  class Line {\n    void go() {\n      save(); // @@ save => ::Cart::save\n    }\n  }\n}\n"),
        ("src/b/Shop.java", "package b;\nimport a.Cart;\npublic class Shop {\n  private Cart cart = new Cart(); // @@ Cart => src/a/Cart.java::Cart\n  void run(Cart other) {\n    cart.save(); // @@ save => src/a/Cart.java::Cart::save\n    other.save(); // @@ save => src/a/Cart.java::Cart::save\n  }\n}\n"),
    ]);
}

#[test]
fn java_interface_defaults_and_overloads() {
    check(&[("A.java", "interface Greeter {\n  default void greet() {}\n}\nclass Host implements Greeter { // @@ extends => ::Greeter\n  void run() {\n    greet(); // @@ greet => ::Greeter::greet\n    log(1); // @@ log -> ::Host::log\n  }\n  void log(int a) {}\n  void log(String a) {}\n}\n")]);
}

#[test]
fn java_static_imports_are_not_dropped() {
    check(&[("a/Util.java", "package a;\npublic class Util {\n  public static void tally() {}\n}\n"), ("b/Run.java", "package b;\nimport static a.Util.tally;\nclass Run {\n  void go() {\n    tally(); // @@ tally -> a/Util.java::Util::tally\n  }\n}\n")]);
}

#[test]
fn java_static_imports_lead_to_the_members_of_the_class() {
    const UTIL: &str = "package a;\npublic class Util {\n  public static void tally() {}\n  public static class Inner {\n    public static void count() {}\n  }\n}\n";
    const OTHER: &str = "package c;\npublic class Other {\n  public static void tally() {}\n  public static void count() {}\n}\n";
    for import in ["a.Util.tally", "a.Util.*"] {
        let run = format!("package b;\nimport static {import};\nclass Run {{\n  void go() {{\n    tally(); // @@ tally => src/a/Util.java::Util::tally\n  }}\n}}\n");
        let files: Files = &[("src/a/Util.java", UTIL), ("src/c/Other.java", OTHER), ("src/b/Run.java", &run)];
        check(files);
        assert_eq!(certain_imports(files), ["src/b/Run.java -> src/a/Util.java"], "{import}");
    }
    check(&[
        ("src/a/Util.java", UTIL),
        ("src/c/Other.java", OTHER),
        ("src/b/Run.java", "package b;\nimport static a.Util.Inner.count;\nclass Run {\n  void go() {\n    count(); // @@ count => src/a/Util.java::Util::Inner::count\n  }\n}\n"),
        ("src/b/Own.java", "package b;\nimport static a.Util.*;\nclass Own {\n  void tally() {}\n  void go() {\n    tally(); // @@ tally => ::Own::tally\n  }\n}\n"),
    ]);
}

#[test]
fn java_a_static_import_from_a_library_is_not_the_projects_own() {
    let files: Files = &[("a/Util.java", "package a;\npublic class Util {\n  public static void assertEquals() {}\n}\n"), ("b/Run.java", "package b;\nimport static org.junit.Assert.assertEquals;\nclass Run {\n  void go() {\n    assertEquals(); // @@ assertEquals -> -\n  }\n}\n")];
    assert_eq!(certain_imports(files), [""; 0]);
    let store = index(files);
    assert_eq!(rows(&store, "SELECT target_name || ' ' || reason FROM unresolved_calls"), set(&["assertEquals external_module"]));
}

#[test]
fn java_a_field_after_the_method_has_its_type_too() {
    check(&[("A.java", "class Cart {\n  void save() {}\n}\nclass Basket {\n  void save() {}\n}\nclass Shop {\n  void run() {\n    cart.save(); // @@ save -> ::Basket::save\n  }\n  private Basket cart;\n}\n")]);
}

#[test]
fn java_a_field_through_this_goes_by_its_type() {
    check(&[("A.java", "class Cart {\n  void save() {}\n}\nclass Basket {\n  void save() {}\n}\nclass Shop {\n  private Basket cart;\n  void run() {\n    this.cart.save(); // @@ save -> ::Basket::save\n  }\n}\n")]);
}

#[test]
fn java_a_constructor_of_an_inner_class_is_not_dropped() {
    check(&[("A.java", "class Outer {\n  static class Inner {}\n}\nclass Run {\n  void go() {\n    new Outer.Inner(); // @@ Inner -> ::Outer::Inner\n  }\n}\n")]);
}

#[test]
fn java_a_type_argument_is_not_a_parent() {
    check(&[("A.java", "class Cart {\n  void save() {}\n}\nclass Repo<T> {\n  void load() {}\n}\nclass CartRepo extends Repo<Cart> { // @@ extends => ::Repo\n  void run() {\n    load(); // @@ load => ::Repo::load\n  }\n}\n")]);
}

#[test]
fn java_a_library_class_is_not_the_file_with_its_name() {
    let files: Files = &[("Date.java", "public class Date {\n  static void now() {}\n}\n"), ("b/Run.java", "package b;\nimport java.sql.Date;\nclass Run {\n  void go() {\n    Date.now(); // @@ now -> -\n  }\n}\n")];
    check(files);
    assert_eq!(certain_imports(files), [""; 0]);
}

#[test]
fn java_super_is_the_parent() {
    check(&[("A.java", "class Base {\n  void save() {}\n}\nclass Cart extends Base { // @@ extends => ::Base\n  void save() {\n    super.save(); // @@ save -> ::Base::save\n  }\n}\n")]);
}

#[test]
fn java_a_method_of_an_anonymous_class_comes_first() {
    check(&[("A.java", "class Shop {\n  void save() {}\n  void run() {\n    new Thread(new Runnable() {\n      public void save() {}\n      public void run() {\n        save(); // @@ save => ::Shop::run::save\n      }\n    });\n  }\n}\n")]);
}

#[test]
fn kotlin_classes_objects_and_top_level_functions() {
    check(&[("a.kt", "package shop\n\nopen class Base {\n    fun load() {}\n}\n\nclass Cart : Base() { // @@ extends => ::Base\n    fun save() {}\n    fun run() {\n        save() // @@ save => ::Cart::save\n        this.save() // @@ save => ::Cart::save\n        load() // @@ load => ::Base::load\n        tally() // @@ tally => ::tally\n    }\n}\n\nobject Clock {\n    fun tick() {}\n}\n\nfun tally() {}\n\nfun run(c: Cart) {\n    c.save() // @@ save => ::Cart::save\n    Clock.tick() // @@ tick => ::Clock::tick\n    val d = Cart() // @@ Cart => ::Cart\n    d.save() // @@ save => ::Cart::save\n}\n")]);
}

#[test]
fn kotlin_imports_of_functions_are_not_dropped() {
    check(&[("shop/util.kt", "package shop.util\n\nfun tally() {}\n"), ("app/main.kt", "package app\n\nimport shop.util.tally\n\nfun run() {\n    tally() // @@ tally -> shop/util.kt::tally\n}\n")]);
}

#[test]
fn kotlin_an_import_can_name_a_member_of_an_object() {
    let other = "package c\n\nobject Other {\n    fun tally() {}\n}\n";
    let run = |import: &str| format!("package b\n\nimport a.Util.{import}\n\nfun run() {{\n    tally() // @@ tally => a/Util.kt::Util::tally\n}}\n");
    let files: Files = &[("a/Util.kt", "package a\n\nobject Util {\n    fun tally() {}\n}\n"), ("c/Other.kt", other), ("b/run.kt", &run("tally"))];
    check(files);
    assert_eq!(certain_imports(files), ["b/run.kt -> a/Util.kt"]);
}

#[test]
fn kotlin_a_parameter_hides_a_function() {
    check(&[("a.kt", "fun save() {}\n\nfun run(save: () -> Unit) {\n    save() // @@ save -> -\n}\n")]);
}

#[test]
fn kotlin_a_type_argument_is_not_a_parent() {
    check(&[("a.kt", "class Cart {\n    fun save() {}\n}\n\nopen class Repo<T> {\n    fun load() {}\n}\n\nclass CartRepo : Repo<Cart>() { // @@ extends => ::Repo\n    fun run() {\n        load() // @@ load => ::Repo::load\n    }\n}\n")]);
}

#[test]
fn kotlin_calls_java_and_back() {
    check(&[("a/Cart.java", "package a;\npublic class Cart {\n  public void save() {}\n}\n"), ("b/run.kt", "package b\n\nimport a.Cart\n\nfun run(c: Cart) {\n    c.save() // @@ save => a/Cart.java::Cart::save\n}\n")]);
}

#[test]
fn kotlin_a_safe_call_keeps_its_receiver() {
    check(&[("a.kt", "class Cart {\n    fun save() {}\n}\n\nclass Shop {\n    fun save() {}\n    fun run(c: Cart?) {\n        c?.save() // @@ save => ::Cart::save\n    }\n}\n")]);
}

#[test]
fn java_the_own_package_comes_before_an_import_of_a_whole_package() {
    check(&[
        ("b/Money.java", "package b;\npublic class Money {\n  public static void tally() {}\n}\n"),
        ("c/Money.java", "package c;\npublic class Money {\n  public static void tally() {}\n}\n"),
        ("c/Run.java", "package c;\nimport b.*;\nclass Run {\n  void go() {\n    Money.tally(); // @@ tally -> c/Money.java::Money::tally\n  }\n}\n"),
    ]);
}
