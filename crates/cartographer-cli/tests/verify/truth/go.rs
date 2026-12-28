use crate::truth::*;

const MOD: (&str, &str) = ("go.mod", "module example.com/shop\n");

#[test]
fn packages_methods_and_aliases() {
    check(&[
        MOD,
        ("store/store.go", "package store\n\ntype Store struct{}\n\nfunc Open() *Store { return nil }\n\nfunc (s *Store) Save() {\n\ts.flush() // @@ flush => ::Store::flush\n}\n\nfunc (s *Store) flush() {}\n"),
        ("cart/cart.go", "package cart\n\nimport (\n\tst \"example.com/shop/store\"\n)\n\nfunc Run(s *st.Store) {\n\tst.Open() // @@ Open => store/store.go::Open\n\ts.Save() // @@ Save -> store/store.go::Store::Save\n\thelp() // @@ help -> cart/help.go::help\n}\n"),
        ("cart/help.go", "package cart\n\nfunc help() {}\n"),
        ("other/help.go", "package other\n\nfunc help() {}\n"),
    ]);
}

#[test]
fn methods_of_a_type_in_another_file_of_the_package() {
    check(&[MOD, ("cart/cart.go", "package cart\n\ntype Cart struct{}\n\nfunc (c *Cart) Run() {\n\tc.save() // @@ save => cart/save.go::Cart::save\n}\n"), ("cart/save.go", "package cart\n\nfunc (c *Cart) save() {}\n")]);
}

#[test]
fn a_call_on_an_interface_is_not_certainly_its_only_implementation() {
    check(&[MOD, ("a.go", "package shop\n\ntype Store interface {\n\tSave()\n}\n\ntype SqlStore struct{}\n\nfunc (s *SqlStore) Save() {}\n\nfunc Run(store Store) {\n\tstore.Save() // @@ Save -> -\n}\n")]);
}

#[test]
fn an_embedded_type_lends_its_methods() {
    check(&[MOD, ("a.go", "package shop\n\ntype Base struct{}\n\nfunc (b *Base) Save() {}\n\ntype Cart struct {\n\tBase\n}\n\nfunc Run(c *Cart) {\n\tc.Save() // @@ Save -> ::Base::Save\n}\n")]);
}

#[test]
fn the_standard_library_is_not_a_folder_of_the_project() {
    let files: Files = &[MOD, ("json/json.go", "package json\n\nfunc Marshal() {}\n"), ("a.go", "package shop\n\nimport \"encoding/json\"\n\nfunc Run() {\n\tjson.Marshal() // @@ Marshal -> -\n}\n")];
    check(files);
    assert_eq!(certain_imports(files), [""; 0]);
}

#[test]
fn another_module_is_not_a_folder_of_the_project() {
    let files: Files = &[MOD, ("s3/s3.go", "package s3\n\nfunc Open() {}\n"), ("a.go", "package shop\n\nimport \"github.com/aws/aws-sdk-go/service/s3\"\n\nfunc Run() {\n\ts3.Open() // @@ Open -> -\n}\n")];
    check(files);
    assert_eq!(certain_imports(files), [""; 0]);
}

#[test]
fn a_variable_hides_a_package_and_a_function() {
    check(&[
        MOD,
        ("store/store.go", "package store\n\nfunc Save() {}\n"),
        ("a.go", "package shop\n\nimport \"example.com/shop/store\"\n\nfunc save() {}\n\nfunc Run(store Other, f func()) {\n\tstore.Save() // @@ Save -> -\n\tif save := f; save != nil {\n\t\tsave() // @@ save -> -\n\t}\n\tsave() // @@ save => ::save\n}\n\nfunc Go() {\n\tstore.Save() // @@ Save => store/store.go::Save\n}\n"),
    ]);
}

#[test]
fn a_variable_name_is_no_proof_of_its_type() {
    check(&[MOD, ("a.go", "package shop\n\ntype Cart struct{}\n\nfunc (c *Cart) Save() {}\n\nfunc Run() {\n\tcart := lib.Basket()\n\tcart.Save() // @@ Save -> -\n}\n")]);
}

#[test]
fn a_constructor_with_a_package_is_a_type() {
    check(&[MOD, ("a.go", "package shop\n\ntype Cart struct{}\n\nfunc (c Cart) Save() {}\n\ntype Order struct{}\n\nfunc (o Order) Save() {}\n\nfunc Run() {\n\tc := &Cart{}\n\tc.Save() // @@ Save => ::Cart::Save\n\tvar o Order\n\to.Save() // @@ Save => ::Order::Save\n}\n")]);
}
