use crate::truth::*;

const A: (&str, &str) = ("a.ts", "export function save() {}\nexport function load() {}\n");

#[test]
fn every_form_of_import_leads_to_the_declaration() {
    check(&[
        A,
        ("cart.ts", "export default class Cart {\n  save() {}\n  static open() {}\n}\n"),
        ("index.ts", "export * from './a';\nexport { default as Cart } from './cart';\n"),
        ("deep/index.ts", "export { save } from '..';\n"),
        ("b.ts", "import { save, load as fetchAll } from './a';\nimport * as a from './a';\nimport Cart from './cart';\nexport function run(c: Cart) {\n  save(); // @@ save => a.ts::save\n  a.load(); // @@ load => a.ts::load\n  c.save(); // @@ save => cart.ts::Cart::save\n  Cart.open(); // @@ open => cart.ts::Cart::open\n  new Cart(); // @@ Cart => cart.ts::Cart\n}\n"),
        ("c.ts", "import { save } from './index';\nexport const run = () => {\n  save(); // @@ save => a.ts::save\n};\n"),
        ("d.ts", "import { save } from './deep';\nexport const run = () => {\n  save(); // @@ save -> a.ts::save\n};\n"),
        ("e.js", "const { save } = require('./a');\nconst a = require('./a');\nfunction run() {\n  save(); // @@ save => a.ts::save\n  a.load(); // @@ load => a.ts::load\n}\n"),
    ]);
}

#[test]
fn a_cycle_of_reexports_ends() {
    check(&[
        ("one.ts", "export * from './two';\nexport function save() {}\n"),
        ("two.ts", "export * from './one';\nexport * from './three';\n"),
        ("three.ts", "export * from './two';\n"),
        ("b.ts", "import { save } from './three';\nexport function run() {\n  save(); // @@ save => one.ts::save\n}\n"),
    ]);
}

#[test]
fn a_long_chain_of_reexports_is_not_dropped() {
    check(&[
        A,
        ("i1.ts", "export * from './a';\n"),
        ("i2.ts", "export * from './i1';\n"),
        ("i3.ts", "export * from './i2';\n"),
        ("i4.ts", "export * from './i3';\n"),
        ("i5.ts", "export * from './i4';\n"),
        ("i6.ts", "export * from './i5';\n"),
        ("b.ts", "import { save } from './i6';\nexport function run() {\n  save(); // @@ save -> a.ts::save\n}\n"),
    ]);
}

#[test]
fn the_nearest_file_of_two_with_one_name() {
    check(&[
        ("one/utils.ts", "export function save() {}\n"),
        ("two/utils.ts", "export function save() {}\n"),
        ("one/b.ts", "import { save } from './utils';\nexport function run() {\n  save(); // @@ save => one/utils.ts::save\n}\n"),
        ("two/b.ts", "import { save } from './utils';\nexport function run() {\n  save(); // @@ save => two/utils.ts::save\n}\n"),
    ]);
}

#[test]
fn inheritance_and_overrides() {
    check(&[
        ("base.ts", "export class Base {\n  save() {}\n  load() {}\n}\n"),
        ("b.ts", "import { Base } from './base';\nexport class Child extends Base { // @@ extends => base.ts::Base\n  save() {}\n  run() {\n    this.save(); // @@ save => ::Child::save\n    this.load(); // @@ load => base.ts::Base::load\n  }\n}\nexport class Other {\n  save() {}\n}\n"),
    ]);
}

#[test]
fn super_is_the_parent() {
    check(&[("b.ts", "class Base {\n  save() {}\n}\nexport class Child extends Base { // @@ extends => ::Base\n  save() {\n    super.save(); // @@ save -> ::Base::save\n  }\n}\n")]);
}

#[test]
fn super_of_a_library_class_is_not_the_method_itself_or_silent() {
    check(&[("b.ts", "import { Component } from 'react';\nexport class Child extends Component {\n  refresh() {\n    super.refresh(); // @@ refresh -> -\n  }\n}\n")]);
}

#[test]
fn a_recursive_call_is_in_the_graph() {
    check(&[("a.ts", "export function visit(n: any) {\n  visit(n.next); // @@ visit -> ::visit\n}\n")]);
}

#[test]
fn closures_and_nested_functions() {
    check(&[
        A,
        ("b.ts", "import { save } from './a';\nexport function outer() {\n  function save() {}\n  const go = () => {\n    save(); // @@ save => ::outer::save\n  };\n  go(); // @@ go => ::outer::go\n}\nexport function other() {\n  [1].forEach(() => save()); // @@ save => a.ts::save\n}\n"),
    ]);
}

#[test]
fn a_call_under_an_alias_is_not_dropped() {
    check(&[A, ("b.ts", "import { save as persist } from './a';\nexport function run() {\n  persist(); // @@ persist -> a.ts::save\n}\n")]);
}

#[test]
fn a_default_import_under_another_name_is_not_dropped() {
    check(&[("a.ts", "export default function connect() {}\n"), ("b.ts", "import db from './a';\nexport function run() {\n  db(); // @@ db -> a.ts::connect\n}\n")]);
}

#[test]
fn functions_named_like_a_builtin_are_not_dropped() {
    check(&[
        ("a.ts", "export function list() {}\nexport function format() {}\nexport function sum() {}\nexport function print() {}\n"),
        ("b.ts", "import { list, format, sum, print } from './a';\nexport function run() {\n  list(); // @@ list -> a.ts::list\n  format(); // @@ format -> a.ts::format\n  sum(); // @@ sum -> a.ts::sum\n  print(); // @@ print -> a.ts::print\n}\n"),
    ]);
}

#[test]
fn methods_named_like_a_builtin_are_not_dropped() {
    check(&[("a.ts", "export class Repo {\n  list() {}\n  set() {}\n  run() {\n    this.list(); // @@ list -> ::Repo::list\n    this.set(); // @@ set -> ::Repo::set\n  }\n}\n")]);
}

#[test]
fn a_constructor_with_a_path_is_not_dropped() {
    check(&[("shop.ts", "export class Cart {}\n"), ("b.ts", "import * as shop from './shop';\nexport function run() {\n  return new shop.Cart(); // @@ Cart -> shop.ts::Cart\n}\n")]);
}

#[test]
fn a_call_that_is_asserted_or_in_brackets_is_not_dropped() {
    check(&[A, ("b.ts", "import { save, load } from './a';\nexport function run() {\n  save!(); // @@ save -> a.ts::save\n  (load)(); // @@ load -> a.ts::load\n}\n")]);
}

#[test]
fn an_arrow_function_in_a_field_can_be_called() {
    check(&[("b.ts", "export class A {\n  refresh = () => {};\n  run() {\n    this.refresh(); // @@ refresh -> -\n  }\n}\n")]);
}

#[test]
fn a_function_assigned_to_exports_can_be_called() {
    check(&[("a.js", "exports.refresh = function () {};\n"), ("b.js", "const a = require('./a');\nfunction run() {\n  a.refresh(); // @@ refresh -> -\n}\n")]);
}

#[test]
fn a_method_of_an_object_from_a_factory_is_not_in_scope() {
    check(&[A, ("b.ts", "import { save } from './a';\nexport function makeStore() {\n  return {\n    save() {},\n    load() {\n      save(); // @@ save -> a.ts::save\n    },\n  };\n}\n")]);
}

#[test]
fn an_object_method_that_wraps_a_function_of_its_name_calls_that() {
    check(&[A, ("b.ts", "import { save } from './a';\nexport function makeStore() {\n  return {\n    save() {\n      save(); // @@ save -> a.ts::save\n    },\n  };\n}\n")]);
}

#[test]
fn this_in_an_object_is_not_the_module() {
    check(&[("b.ts", "export function save() {}\nexport const api = {\n  save() {},\n  load() {\n    this.save(); // @@ save -> -\n  },\n};\n")]);
}

#[test]
fn this_in_an_anonymous_class_is_not_the_module() {
    check(&[("b.ts", "export function save() {}\nexport default class {\n  load() {\n    this.save(); // @@ save -> -\n  }\n}\n")]);
}

#[test]
fn a_function_of_a_namespace_is_not_in_scope_outside() {
    check(&[A, ("b.ts", "import { save } from './a';\nnamespace Old {\n  export function save() {}\n}\nexport function run() {\n  save(); // @@ save -> a.ts::save\n  Old.save();\n}\n")]);
}

#[test]
fn a_require_in_a_function_hides_the_function_of_the_file() {
    check(&[("a.js", "function save() {}\nmodule.exports = { save };\n"), ("b.js", "function save() {}\nfunction run() {\n  const { save } = require('./a');\n  save(); // @@ save -> a.js::save\n}\nmodule.exports = { run };\n")]);
}

#[test]
fn a_dynamic_import_hides_the_function_of_the_file() {
    check(&[A, ("b.ts", "function save() {}\nexport async function run() {\n  const { save } = await import('./a');\n  save(); // @@ save -> a.ts::save\n}\n")]);
}

const CART: (&str, &str) = ("cart.ts", "export class Cart {\n  save() {}\n}\n");

#[test]
fn a_variable_name_is_no_proof_of_its_type() {
    check(&[CART, ("b.ts", "import { Cart } from './cart';\nexport const all: Cart[] = [];\nexport function run(cart: any) {\n  cart.save(); // @@ save -> -\n}\n")]);
}

#[test]
fn a_stated_type_outweighs_the_name_of_the_variable() {
    check(&[("b.ts", "export class Cart {\n  save() {}\n}\nexport interface Basket {\n  save(): void;\n}\nexport function run(cart: Basket) {\n  cart.save(); // @@ save -> -\n}\n")]);
}

#[test]
fn a_call_on_an_interface_is_not_certainly_its_only_implementation() {
    check(&[("b.ts", "export interface Repo {\n  save(): void;\n}\nexport class SqlRepo implements Repo { // @@ extends => ::Repo\n  save() {}\n}\nexport function run(repo: Repo) {\n  repo.save(); // @@ save -> -\n}\n")]);
}

#[test]
fn a_type_that_the_caller_uses_elsewhere_is_no_proof() {
    check(&[CART, ("b.ts", "import { Cart } from './cart';\nimport { client } from 'lib';\nexport function run() {\n  const c = new Cart(); // @@ Cart => cart.ts::Cart\n  client().save(); // @@ save -> -\n  return c;\n}\n")]);
}

#[test]
fn an_argument_is_not_the_receiver() {
    check(&[CART, ("b.ts", "import { Cart } from './cart';\nimport { receiptFor } from 'lib';\nexport function run(cart: Cart) {\n  receiptFor(cart).save(); // @@ save -> -\n}\n")]);
}

#[test]
fn a_variable_can_be_assigned_another_type() {
    check(&[("b.js", "export class Cart {\n  save() {}\n}\nexport class Order {\n  save() {}\n}\nexport function run() {\n  let c = new Cart(); // @@ Cart => ::Cart\n  c = new Order(); // @@ Order => ::Order\n  c.save(); // @@ save -> ::Order::save\n}\n")]);
}

#[test]
fn a_type_argument_is_not_a_parent() {
    check(&[("b.ts", "export class Cart {\n  save() {}\n}\nexport class Repo<T> {\n  load() {}\n}\nexport class CartRepo extends Repo<Cart> { // @@ extends => ::Repo\n  run() {\n    this.load(); // @@ load => ::Repo::load\n  }\n}\n")]);
}

#[test]
fn a_block_that_is_called_at_once_calls_only_what_is_in_it() {
    check(&[("b.ts", "export class Cart {\n  save() {}\n}\n(async () => {\n  const cart = new Cart(); // @@ Cart => ::Cart\n  cart.save(); // @@ save => ::Cart::save\n})();\n")]);
}

#[test]
fn static_and_instance_methods_of_one_name_are_told_apart_or_ambiguous() {
    check(&[("b.ts", "export class Cart {\n  static save() {}\n  save() {}\n}\nexport function run(c: Cart) {\n  c.save(); // @@ save -> ::Cart::save\n  Cart.save(); // @@ save -> ::Cart::save\n}\n")]);
}

#[test]
fn a_static_method_is_not_called_on_an_instance() {
    check(&[("b.ts", "class Base {\n  save() {}\n}\nexport class Cart extends Base { // @@ extends => ::Base\n  static save() {}\n}\nexport function run(c: Cart) {\n  c.save(); // @@ save -> ::Base::save\n}\n")]);
}

#[test]
fn a_loop_a_catch_and_a_pattern_hide_functions() {
    check(&[("b.ts", "export function save() {}\nexport function run(xs: any[]) {\n  for (const save of xs) {\n    save(); // @@ save -> -\n  }\n  try {\n    save(); // @@ save => ::save\n  } catch (save) {\n    save(); // @@ save -> -\n  }\n  const [a, { b: save }] = xs;\n  save(); // @@ save -> -\n}\n")]);
}

#[test]
fn an_assigned_variable_hides_nothing_before_its_block() {
    check(&[("b.ts", "export function save() {}\nexport function run(o: any) {\n  if (o) {\n    const save = o.x;\n    save(); // @@ save -> -\n  }\n  save(); // @@ save => ::save\n}\n")]);
}

#[test]
fn overloads_are_one_function() {
    check(&[("b.ts", "export function save(a: string): void;\nexport function save(a: number): void;\nexport function save(a: any) {}\nexport function run() {\n  save(1); // @@ save => ::save\n}\n")]);
}

#[test]
fn a_mixed_in_type_is_not_a_function() {
    check(&[("b.ts", "export class Base {\n  save() {}\n}\nexport interface Cart {\n  save(): void;\n}\nexport function Cart() {}\nexport class Mine extends Base { // @@ extends => ::Base\n  run() {\n    Cart(); // @@ Cart => ::Cart\n  }\n}\n")]);
}

#[test]
fn a_method_on_a_field_goes_by_the_type_of_the_field() {
    check(&[CART, ("b.ts", "import { Cart } from './cart';\nexport class Order {\n  save() {}\n}\nexport class Shop {\n  private cart: Order;\n  constructor(private order: Cart) {}\n  run() {\n    this.cart.save(); // @@ save => ::Order::save\n    this.order.save(); // @@ save => cart.ts::Cart::save\n  }\n}\n")]);
}

#[test]
fn a_type_of_the_same_name_from_elsewhere_is_not_mixed_up() {
    check(&[CART, ("other.ts", "export class Cart {\n  save() {}\n}\n"), ("b.ts", "import { Cart } from './other';\nexport function run(c: Cart) {\n  c.save(); // @@ save => other.ts::Cart::save\n}\n")]);
}

#[test]
fn a_method_that_the_type_lacks_is_not_taken_from_a_namesake() {
    check(&[("lib/cart.ts", "export class Cart {\n  save() {}\n}\n"), ("b.ts", "import { Cart } from '@vendor/shop';\nexport function run(c: Cart) {\n  c.save(); // @@ save -> -\n}\n")]);
}

#[test]
fn a_part_of_a_package_is_not_a_file_of_the_project() {
    let files: Files = &[("src/firebase/auth.ts", "export function signIn() {}\n"), ("src/b.ts", "import { signIn } from 'firebase/auth';\nexport function run() {\n  signIn(); // @@ signIn -> -\n}\n")];
    check(files);
    assert_eq!(certain_imports(files), [""; 0]);
}

#[test]
fn a_generator_function_can_be_called() {
    check(&[("a.ts", "export function* walkAll() {}\n"), ("b.ts", "import { walkAll } from './a';\nexport function run() {\n  walkAll(); // @@ walkAll => a.ts::walkAll\n}\n")]);
}
