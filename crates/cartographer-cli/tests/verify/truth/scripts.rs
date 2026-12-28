//! PHP, Ruby, Swift, R and MATLAB
use crate::truth::*;

#[test]
fn php_namespaces_uses_and_methods() {
    check(&[
        ("src/Cart.php", "<?php\nnamespace App;\nclass Base {\n  function load() {}\n}\nclass Cart extends Base { // @@ extends => ::Base\n  function save() {\n    $this->load(); // @@ load => ::Base::load\n    self::open(); // @@ open => ::Cart::open\n  }\n  static function open() {}\n}\n"),
        ("run.php", "<?php\nuse App\\Cart;\nfunction run(Cart $c) {\n  $c->save(); // @@ save -> src/Cart.php::Cart::save\n  Cart::open(); // @@ open -> src/Cart.php::Cart::open\n}\n"),
    ]);
}

#[test]
fn php_a_plain_call_is_not_a_method_and_a_trait_is_not_dropped() {
    check(&[("a.php", "<?php\nfunction save() {}\ntrait Ships {\n  function ship() {}\n}\nclass Cart {\n  use Ships;\n  function save() {}\n  function run() {\n    save(); // @@ save => ::save\n    $this->ship(); // @@ ship -> ::Ships::ship\n  }\n}\n")]);
}

#[test]
fn php_parent_is_the_parent() {
    check(&[("a.php", "<?php\nclass Base {\n  function save() {}\n}\nclass Cart extends Base { // @@ extends => ::Base\n  function save() {\n    parent::save(); // @@ save -> ::Base::save\n  }\n}\n")]);
}

#[test]
fn php_a_variable_name_is_no_proof_of_its_type() {
    check(&[("a.php", "<?php\nclass Cart {\n  function save() {}\n}\nfunction run($cart) {\n  $cart->save(); // @@ save -> -\n}\n")]);
}

#[test]
fn php_functions_named_like_a_builtin_are_not_dropped() {
    check(&[("a.php", "<?php\nclass Repo {\n  function list() {}\n  function run() {\n    $this->list(); // @@ list -> ::Repo::list\n  }\n}\n")]);
}

#[test]
fn ruby_classes_modules_and_self() {
    check(&[("cart.rb", "module Shop\n  class Base\n    def fetch_all; end\n  end\n\n  class Cart < Base # @@ extends => ::Shop::Base\n    def self.open; end\n\n    def save; end\n\n    def run\n      save() # @@ save => ::Shop::Cart::save\n      self.save # @@ save => ::Shop::Cart::save\n      fetch_all() # @@ fetch_all => ::Shop::Base::fetch_all\n      Cart.open # @@ open => ::Shop::Cart::open\n    end\n  end\nend\n")]);
}

#[test]
fn ruby_required_files_and_mixins() {
    check(&[("lib/ships.rb", "module Ships\n  def ship; end\nend\n"), ("lib/cart.rb", "require_relative 'ships'\n\nclass Cart\n  include Ships # @@ extends -> lib/ships.rb::Ships\n\n  def run\n    ship() # @@ ship -> lib/ships.rb::Ships::ship\n  end\nend\n")]);
}

#[test]
fn ruby_a_call_without_brackets_is_not_dropped() {
    check(&[("a.rb", "class Cart\n  def refresh; end\n\n  def run\n    refresh # @@ refresh -> ::Cart::refresh\n  end\nend\n")]);
}

#[test]
fn ruby_a_variable_name_is_no_proof_of_its_type() {
    check(&[("a.rb", "class Cart\n  def save; end\nend\n\ndef run(cart)\n  cart.save # @@ save -> -\nend\n")]);
}

#[test]
fn swift_classes_extensions_and_protocols() {
    check(&[("a.swift", "protocol Greeter {\n    func greet()\n}\n\nextension Greeter {\n    func wave() {}\n}\n\nclass Base {\n    func load() {}\n}\n\nclass Cart: Base { // @@ extends => ::Base\n    func save() {}\n    func run() {\n        save() // @@ save => ::Cart::save\n        self.save() // @@ save => ::Cart::save\n        load() // @@ load => ::Base::load\n        ship() // @@ ship => ::Cart::ship\n    }\n}\n\nextension Cart {\n    func ship() {}\n}\n\nfunc run(c: Cart) {\n    c.save() // @@ save => ::Cart::save\n    let d = Cart() // @@ Cart => ::Cart\n    d.ship() // @@ ship => ::Cart::ship\n}\n")]);
}

#[test]
fn swift_a_type_argument_is_not_a_parent() {
    check(&[("a.swift", "class Cart {\n    func save() {}\n}\n\nclass Repo<T> {\n    func load() {}\n}\n\nclass CartRepo: Repo<Cart> { // @@ extends => ::Repo\n    func run() {\n        load() // @@ load => ::Repo::load\n    }\n}\n")]);
}

#[test]
fn swift_an_optional_call_and_a_closure_parameter() {
    check(&[("a.swift", "class Cart {\n    func save() {}\n}\n\nclass Shop {\n    func save() {}\n    func run(c: Cart?, save: () -> Void) {\n        c?.save() // @@ save => ::Cart::save\n        save() // @@ save -> -\n    }\n}\n")]);
}

#[test]
fn r_functions_and_sourced_files() {
    check(&[("R/stats.R", "tally <- function(x) x\n"), ("run.R", "source(\"R/stats.R\")\nhelp_me <- function() 1\nrun <- function() {\n  tally(1) # @@ tally => R/stats.R::tally\n  help_me() # @@ help_me => ::help_me\n}\n")]);
}

#[test]
fn r_a_function_as_parameter_hides_a_function() {
    check(&[("a.R", "save_it <- function() 1\nrun <- function(save_it) {\n  save_it() # @@ save_it -> -\n}\n")]);
}

#[test]
fn matlab_functions_and_methods() {
    check(&[("Cart.m", "classdef Cart < handle\n  methods\n    function save(obj)\n    end\n    function run(obj)\n      obj.save(); % @@ save -> ::Cart::save\n    end\n  end\nend\n"), ("tally.m", "function r = tally(x)\n  r = helper(x); % @@ helper => ::helper\nend\n\nfunction r = helper(x)\n  r = x;\nend\n"), ("main.m", "function main()\n  tally(1); % @@ tally -> tally.m::tally\nend\n")]);
}

#[test]
fn ruby_a_method_named_load_is_not_dropped() {
    check(&[("a.rb", "class Cart\n  def load; end\n\n  def run\n    self.load # @@ load -> ::Cart::load\n  end\nend\n")]);
}
