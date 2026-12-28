//! C#
use crate::truth::*;

#[test]
fn namespaces_types_and_inheritance() {
    check(&[
        ("Base.cs", "namespace Shop.Core;\npublic class Base {\n  protected void Load() {}\n}\n"),
        ("Cart.cs", "using Shop.Core;\nnamespace Shop.Web;\npublic class Cart : Base { // @@ extends => Base.cs::Base\n  public void Save() {}\n  void Run(Cart other) {\n    Save(); // @@ Save => ::Cart::Save\n    this.Save(); // @@ Save => ::Cart::Save\n    other.Save(); // @@ Save => ::Cart::Save\n    Load(); // @@ Load -> Base.cs::Base::Load\n  }\n}\n"),
    ]);
}

#[test]
fn a_conditional_call_keeps_its_receiver() {
    check(&[("A.cs", "class Cart {\n  public void Save() {}\n}\nclass Shop {\n  void Save() {}\n  void Run(Cart c) {\n    c?.Save(); // @@ Save -> ::Cart::Save\n  }\n}\n")]);
}

#[test]
fn a_type_argument_with_a_path_is_not_the_method() {
    check(&[("A.cs", "class Outer {\n  public class Item {}\n}\nclass Shop {\n  void Load<T>() {}\n  void Run() {\n    Load<Outer.Item>(); // @@ Load -> ::Shop::Load\n  }\n}\n")]);
}

#[test]
fn a_type_argument_is_not_a_parent() {
    check(&[("A.cs", "class Cart {\n  public void Save() {}\n}\nclass Repo<T> {\n  public void Load() {}\n}\nclass CartRepo : Repo<Cart> { // @@ extends => ::Repo\n  void Run() {\n    Load(); // @@ Load => ::Repo::Load\n  }\n}\n")]);
}

#[test]
fn partial_classes_static_usings_and_extensions_are_not_dropped() {
    check(&[
        ("One.cs", "namespace N;\npublic partial class Cart {\n  void Run() {\n    Tally(); // @@ Tally -> Two.cs::Cart::Tally\n  }\n}\n"),
        ("Two.cs", "namespace N;\npublic partial class Cart {\n  void Tally() {}\n}\n"),
        ("Ext.cs", "namespace N;\npublic static class CartExtensions {\n  public static void Ship(this Cart c) {}\n}\n"),
        ("Run.cs", "using N;\nusing static N.CartExtensions;\nclass Run {\n  void Go(Cart c) {\n    c.Ship(); // @@ Ship -> Ext.cs::CartExtensions::Ship\n    Ship(c); // @@ Ship -> Ext.cs::CartExtensions::Ship\n  }\n}\n"),
    ]);
}

#[test]
fn a_static_using_leads_to_the_members_of_the_class() {
    for util in ["namespace N;\npublic static class Util {\n  public static void Tally() {}\n}\n", "namespace N {\n  public static class Util {\n    public static void Tally() {}\n  }\n}\n"] {
        let target = if util.starts_with("namespace N;") { "Util::Tally" } else { "N::Util::Tally" };
        let run = format!("using static N.Util;\nclass Run {{\n  void Go() {{\n    Tally(); // @@ Tally => Tools.cs::{target}\n  }}\n}}\n");
        let files: Files = &[("Tools.cs", util), ("More.cs", "namespace N;\npublic class More {}\n"), ("Other.cs", "namespace M;\npublic class Other {\n  public static void Tally() {}\n}\n"), ("Run.cs", &run)];
        check(files);
        assert_eq!(certain_imports(files), ["Run.cs -> Tools.cs"]);
    }
}

#[test]
fn a_library_namespace_is_not_a_folder_of_the_project() {
    let files: Files = &[("IO/File.cs", "namespace Shop.IO;\npublic class File {\n  public static void Exists() {}\n}\n"), ("Run.cs", "using System.IO;\nclass Run {\n  void Go() {\n    File.Exists(); // @@ Exists -> -\n  }\n}\n")];
    check(files);
    assert_eq!(certain_imports(files), [""; 0]);
}

#[test]
fn a_property_goes_by_its_type() {
    check(&[("A.cs", "class Cart {\n  public void Save() {}\n}\nclass Basket {\n  public void Save() {}\n}\nclass Shop {\n  Basket Cart { get; set; }\n  void Run() {\n    this.Cart.Save(); // @@ Save -> ::Basket::Save\n  }\n}\n")]);
}

#[test]
fn the_own_namespace_comes_before_a_using() {
    check(&[
        ("b/Money.cs", "namespace B;\npublic class Money {\n  public static void Tally() {}\n}\n"),
        ("c/Money.cs", "namespace C;\npublic class Money {\n  public static void Tally() {}\n}\n"),
        ("c/Run.cs", "using B;\nnamespace C;\nclass Run {\n  void Go() {\n    Money.Tally(); // @@ Tally -> c/Money.cs::Money::Tally\n  }\n}\n"),
    ]);
}
