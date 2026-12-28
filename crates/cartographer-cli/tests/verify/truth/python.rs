use crate::truth::*;

#[test]
fn every_form_of_import_leads_to_the_declaration() {
    check(&[
        ("shop/__init__.py", "from .cart import total\nfrom .cart import Cart\n"),
        ("shop/cart.py", "from . import util\nfrom .util import *\n\n\ndef total():\n    util.tally()  # @@ tally => shop/util.py::tally\n    tally()  # @@ tally => shop/util.py::tally\n\n\nclass Cart:\n    def save(self): pass\n"),
        ("shop/util.py", "def tally(): pass\n"),
        ("shop/sub/deep.py", "from ..util import tally\nfrom ... import app\n\n\ndef run():\n    tally()  # @@ tally => shop/util.py::tally\n    app.main()  # @@ main => app.py::main\n"),
        ("app.py", "import shop.util\nimport shop.cart as c\nfrom shop import total, Cart\n\n\ndef main():\n    shop.util.tally()  # @@ tally => shop/util.py::tally\n    c.total()  # @@ total => shop/cart.py::total\n    total()  # @@ total => shop/cart.py::total\n    cart = Cart()  # @@ Cart => shop/cart.py::Cart\n    cart.save()  # @@ save => shop/cart.py::Cart::save\n"),
    ]);
}

#[test]
fn self_cls_and_inheritance() {
    check(&[("a.py", "class Base:\n    def load(self): pass\n\n    @classmethod\n    def open(cls): pass\n\n\nclass Cart(Base):  # @@ extends => ::Base\n    def save(self): pass\n\n    @classmethod\n    def make(cls):\n        cls.open()  # @@ open => ::Base::open\n\n    def run(self):\n        self.save()  # @@ save => ::Cart::save\n        self.load()  # @@ load => ::Base::load\n\n\nclass Other:\n    def save(self): pass\n")]);
}

#[test]
fn super_is_the_parent() {
    check(&[("a.py", "class Base:\n    def save(self): pass\n\n\nclass Cart(Base):  # @@ extends => ::Base\n    def save(self):\n        super().save()  # @@ save -> ::Base::save\n")]);
}

#[test]
fn super_of_a_library_class_is_not_the_method_itself_or_silent() {
    check(&[("a.py", "from lib import Base\n\n\nclass Cart(Base):\n    def refresh(self):\n        super().refresh()  # @@ refresh -> -\n")]);
}

#[test]
fn decorated_and_nested_functions() {
    check(&[("a.py", "import functools\n\n\ndef logged(f):\n    @functools.wraps(f)\n    def inner(*a):\n        return f(*a)\n    return inner\n\n\n@logged\ndef save(): pass\n\n\ndef run():\n    def save(): pass\n    save()  # @@ save => ::run::save\n\n\ndef other():\n    save()  # @@ save => ::save\n")]);
}

#[test]
fn an_import_in_a_function_hides_the_function_of_the_file() {
    check(&[("a.py", "def save(): pass\n"), ("b.py", "def save(): pass\n\n\ndef run():\n    from a import save\n    save()  # @@ save -> a.py::save\n")]);
}

#[test]
fn an_import_in_one_function_does_not_reach_another() {
    check(&[("a.py", "def save(): pass\n"), ("b.py", "def one():\n    from a import save\n    save()  # @@ save => a.py::save\n\n\ndef two(save):\n    save()  # @@ save -> -\n")]);
}

#[test]
fn a_variable_of_one_of_two_types() {
    check(&[("a.py", "class Cart:\n    def save(self): pass\n\n\nclass Order:\n    def save(self): pass\n\n\ndef run(x):\n    if x:\n        c = Cart()  # @@ Cart => ::Cart\n    else:\n        c = Order()  # @@ Order => ::Order\n    c.save()  # @@ save -> -\n")]);
}

#[test]
fn a_variable_name_is_no_proof_of_its_type() {
    check(&[("a.py", "class Cart:\n    def save(self): pass\n\n\ndef run(cart):\n    cart.save()  # @@ save -> -\n")]);
}

#[test]
fn a_stated_type_outweighs_the_name_of_the_variable() {
    check(&[("a.py", "from lib import Basket\n\n\nclass Cart:\n    def save(self): pass\n\n\ndef run(cart: Basket):\n    cart.save()  # @@ save -> -\n")]);
}

#[test]
fn a_library_is_not_the_file_with_the_last_part_of_its_name() {
    let files: Files = &[("utils.py", "def secure_filename(): pass\n"), ("b.py", "from werkzeug.utils import secure_filename\n\n\ndef run():\n    secure_filename()  # @@ secure_filename -> -\n")];
    check(files);
    assert_eq!(certain_imports(files), [""; 0]);
}

#[test]
fn an_import_of_the_standard_library_is_not_a_file_of_the_project() {
    let files: Files = &[("parser.py", "def parse(): pass\n"), ("b.py", "from email.parser import parse\n\n\ndef run():\n    parse()  # @@ parse -> -\n")];
    check(files);
    assert_eq!(certain_imports(files), [""; 0]);
}

#[test]
fn a_star_import_leaves_out_private_names() {
    check(&[("a.py", "def _tally(): pass\n"), ("b.py", "from a import *\n\n\ndef run():\n    _tally()  # @@ _tally -> -\n")]);
}

#[test]
fn a_call_under_an_alias_is_not_dropped() {
    check(&[("a.py", "def save(): pass\n"), ("b.py", "from a import save as persist\n\n\ndef run():\n    persist()  # @@ persist -> a.py::save\n")]);
}

#[test]
fn functions_named_like_a_builtin_are_not_dropped() {
    check(&[("a.py", "class Repo:\n    def list(self): pass\n\n    def format(self): pass\n\n    def run(self):\n        self.list()  # @@ list -> ::Repo::list\n        self.format()  # @@ format -> ::Repo::format\n")]);
}

#[test]
fn a_comprehension_a_with_and_a_walrus_hide_functions() {
    check(&[("a.py", "def save(): pass\n\n\ndef one(xs):\n    return [save() for save in xs]  # @@ save -> -\n\n\ndef two(x):\n    with x as save:\n        save()  # @@ save -> -\n\n\ndef three(x):\n    if (save := x):\n        save()  # @@ save -> -\n\n\ndef four(*save, **k):\n    save()  # @@ save -> -\n")]);
}

#[test]
fn a_field_has_the_type_that_init_gives_it() {
    check(&[("a.py", "class Cart:\n    def save(self): pass\n\n\nclass Order:\n    def save(self): pass\n\n\nclass Shop:\n    def __init__(self, order: Order):\n        self.cart = Cart()  # @@ Cart => ::Cart\n        self.order: Order = order\n\n    def run(self):\n        self.cart.save()  # @@ save => ::Cart::save\n        self.order.save()  # @@ save => ::Order::save\n")]);
}

#[test]
fn a_type_argument_is_not_a_parent() {
    check(&[("a.py", "class Cart: pass\n\n\nclass Repo:\n    def load(self): pass\n\n\nclass CartRepo(Repo[Cart]):  # @@ extends -> ::Repo\n    def run(self):\n        self.load()  # @@ load -> ::Repo::load\n")]);
}

#[test]
fn a_method_is_not_in_the_scope_of_its_class() {
    check(&[("a.py", "def save(): pass\n\n\nclass Cart:\n    def save(self): pass\n\n    def run(self):\n        save()  # @@ save => ::save\n")]);
}
