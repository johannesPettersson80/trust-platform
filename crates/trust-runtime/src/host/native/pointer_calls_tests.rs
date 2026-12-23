//! What a call through a pointer reaches, read from LLVM code in the form that the toolchain's
//! compiler writes (specification 44 §8.5). Each expected set is worked out by hand from the rule:
//! every function of the call's result and parameter types whose address the module takes.

use trust_runtime_core::native::image::Target;

use super::{read, PointerCalls};

fn calls(llvm: &str) -> PointerCalls {
    read(llvm, Target::Aarch64).expect("the code reads")
}

/// The functions that the calls through pointers of `caller` can reach.
fn reached<'a>(calls: &'a PointerCalls, caller: &str) -> Vec<&'a str> {
    calls.reached.get(caller).map_or_else(Vec::new, |callees| {
        callees.iter().map(String::as_str).collect()
    })
}

/// Specification 44 §8.5: the direct calls are those of the module's own functions, each once and by
/// its own name. `caller` calls `body` twice by its second name, and itself, and `plain` calls it by its
/// own; `outside` and the compiler's `llvm.trap` are only declared, and the call through a pointer names
/// nobody. Catches a call that is left out because it gives the second name, and one of a function that
/// is not there.
#[test]
fn a_direct_call_names_a_function_of_the_module() {
    let calls = calls(
        "@second = unnamed_addr alias i32 (i32), ptr @body
declare i32 @outside(i32)
declare void @llvm.trap()
define internal i32 @body(i32 %0) {
  ret i32 %0
}
define i32 @caller(ptr %f) {
  %1 = tail call noundef i32 @second(i32 1)
  %2 = call i32 @second(i32 %1)
  %3 = call i32 @outside(i32 %2)
  %4 = call i32 %f(i32 %3)
  %5 = musttail call i32 @caller(ptr @body)
  call void @llvm.trap()
  ret i32 %5
}
define i32 @plain() {
  %1 = call i32 @body(i32 1)
  ret i32 %1
}
",
    );
    let direct: Vec<(&str, Vec<&str>)> = calls
        .direct
        .iter()
        .map(|(caller, callees)| {
            let callees = callees.iter().map(String::as_str).collect();
            (caller.as_str(), callees)
        })
        .collect();
    assert_eq!(
        direct,
        [("caller", vec!["body", "caller"]), ("plain", vec!["body"])]
    );
    assert_eq!(reached(&calls, "caller"), ["body"]);
}

/// `caller` calls a rule, a function of `i32 (i32)`, through a pointer. The module takes the
/// addresses of such functions: of `chosen` in an instruction, of `kept in a table` and
/// `( beside a text` in constants, of `given` in the arguments of a function and `handed (over` in
/// those of a call through a pointer, and of `asked` in inline assembly; of `wide`, `pair`, `both` and
/// `any`, which have other types; and of none else: `called` is only called, `unwinds` and
/// `retained` stand in what no program runs, `quoted` in texts and a comment.
const RULES: &str = r#"; ModuleID = 'probe'
source_filename = "probe"
target triple = "aarch64-unknown-linux-gnu"

@text = private unnamed_addr constant [18 x i8] c"ptr @quoted, (\22 {", align 1, !guid !0
@table = private unnamed_addr constant <{ ptr, [8 x i8], ptr }> <{ ptr @any, [8 x i8] zeroinitializer, ptr @"kept in a table" }>, align 8
@mixed = private constant <{ [13 x i8], ptr }> <{ [13 x i8] c"({ptr @quoted,", ptr @"( beside a text" }>, align 8
@llvm.compiler.used = appending global [1 x ptr] [ptr @retained], section "llvm.metadata"

; rules::caller
; Function Attrs: nounwind
define internal fastcc noundef i32 @caller(ptr noalias noundef align 8 dereferenceable(16) %rules, i32 noundef range(i32 0, 17) %x) unnamed_addr #1 personality ptr @unwinds !guid !1 {
start:
  %even = icmp eq i32 %x, 0
  %chosen = select i1 %even, ptr @chosen, ptr @wide
  store ptr %chosen, ptr %rules, align 8
  %rule = load ptr, ptr %rules, align 8, !nonnull !2
  %0 = tail call noundef i32 %rule(i32 noundef range(i32 0, 17) %x) #2, !noalias !3
  %1 = tail call fastcc i32 @called(i32 %0) #2
  call void @take(ptr nonnull @given, ptr align 8 @pair, ptr @both)
  call void %rules(ptr nonnull @"handed (over") #2, !noalias !3
  call void asm sideeffect "", "r,~{memory}"(ptr nonnull @asked) #2
  switch i32 %1, label %bb2 [
    i32 0, label %bb1
  ]

bb1:                                              ; preds = %start, @quoted
  ret i32 %1

bb2:                                              ; preds = %start
  ret i32 %0
}

define noundef range(i32 0, 9) i32 @chosen(i32 noundef %0) unnamed_addr #3 {
  ret i32 %0
}

define internal i32 @"kept in a table"(i32 returned %0) #3 {
  ret i32 %0
}

declare noundef i32 @given(i32 noundef) unnamed_addr #4
declare i32 @asked(i32)
declare i32 @"handed (over"(i32)
declare i32 @"( beside a text"(i32)
declare i32 @called(i32)
declare i32 @unwinds(i32)
declare i32 @any(...) unnamed_addr #4
declare i32 @retained(i32)
declare i32 @quoted(i32)
declare i32 @wide(i64)
declare { i32, i32 } @pair(i32)
declare i32 @both(i32, i32)
declare void @take(ptr captures(none), ptr, ptr)

attributes #1 = { nounwind "target-cpu"="generic" }

!0 = !{i64 1}
!2 = !{}
"#;

#[test]
fn a_call_through_a_pointer_reaches_the_functions_of_its_types_whose_address_is_taken() {
    // Catches a use of a function that is missed (in a constant, an argument, inline assembly), an
    // attribute taken for a type, a function counted that has other types or is only called, a name
    // read from a text, a comment or what only the link reads, and arguments that a bracket in a name
    // or a text does not end where they do.
    let calls = calls(RULES);
    assert_eq!(
        reached(&calls, "caller"),
        [
            "( beside a text",
            "asked",
            "chosen",
            "given",
            "handed (over",
            "kept in a table"
        ]
    );
    assert_eq!(
        calls.reached.len(),
        1,
        "one function calls through a pointer"
    );
    let mut defined: Vec<&str> = calls.defined.keys().map(String::as_str).collect();
    defined.sort_unstable();
    assert_eq!(defined, ["caller", "chosen", "kept in a table"]);
}

#[test]
fn the_types_of_structures_arrays_and_vectors_count() {
    // The callee takes a packed structure, a pointer to a copy and a vector, and returns a
    // structure with an array of two numbers: `same` has these types, the others differ in one
    // of them each. Catches types compared by their first word, or a call without its result.
    let calls = calls(
        "define { i32, [2 x i64] } @same(<{ i8, i32 }> %0, ptr byval([4 x i8]) align 4 %1, <4 x i32> %2) {
  ret { i32, [2 x i64] } zeroinitializer
}
declare { i32, [3 x i64] } @result(<{ i8, i32 }>, ptr, <4 x i32>)
declare { i32, [2 x i64] } @first({ i8, i32 }, ptr, <4 x i32>)
declare { i32, [2 x i64] } @second(<{ i8, i32 }>, i32, <4 x i32>)
declare { i32, [2 x i64] } @third(<{ i8, i32 }>, ptr, <2 x i32>)
declare { i32, [2 x i64] } @fewer(<{ i8, i32 }>, ptr)
@all = constant [6 x ptr] [ptr @same, ptr @result, ptr @first, ptr @second, ptr @third, ptr @fewer]
define void @caller(ptr %f, <{ i8, i32 }> %a, ptr %b, <4 x i32> %c) {
  %1 = call { i32, [2 x i64] } %f(<{ i8, i32 }> %a, ptr byval([4 x i8]) align 4 %b, <4 x i32> %c)
  ret void
}
",
    );
    assert_eq!(reached(&calls, "caller"), ["same"]);
}

#[test]
fn an_address_and_a_number_of_its_size_are_one_type() {
    // Built for ARMv7, a function that calls a `fn(*const Row, u32)` and one that calls a
    // `fn(usize, u32)`, with the same code otherwise, got one body, whose call has the types of
    // the first (tried on 23 December 2026). So a call of `i32 (ptr, i32)` reaches a function whose
    // first parameter is a number of an address's size, 64 bits here on AArch64 and 32 on ARMv7,
    // and none whose first parameter is the other number; in a structure and an array too. Catches
    // a call that is left out because its body has the types of the other function.
    let llvm = "declare i32 @address(ptr, i32)
declare i32 @wide(i64, i32)
declare i32 @narrow(i32, i32)
declare { [2 x ptr], i32 } @addresses()
declare { [2 x i64], i32 } @wides()
declare { [2 x i32], i32 } @narrows()
@all = constant [6 x ptr] [ptr @address, ptr @wide, ptr @narrow, ptr @addresses, ptr @wides, ptr @narrows]
define void @one(ptr %f, ptr %a) {
  %1 = call i32 %f(ptr %a, i32 1)
  ret void
}
define void @two(ptr %f) {
  %1 = call { [2 x ptr], i32 } %f()
  ret void
}
";
    for (target, one, two) in [
        (Target::Aarch64, ["address", "wide"], ["addresses", "wides"]),
        (
            Target::Armv7,
            ["address", "narrow"],
            ["addresses", "narrows"],
        ),
        (
            Target::Wasm,
            ["address", "narrow"],
            ["addresses", "narrows"],
        ),
    ] {
        let calls = read(llvm, target).expect("the code reads");
        assert_eq!(reached(&calls, "one"), one, "{target:?}");
        assert_eq!(reached(&calls, "two"), two, "{target:?}");
    }
}

#[test]
fn a_list_of_the_compiler_limits_no_call() {
    // LLVM's `!callees` lists `a` and `b` for the call of `caller`. The compiler wrote such a list
    // beside a call that reached two more functions: it had given two functions with the same code
    // one body, with the list of one (tried on 23 December 2026). So the call reaches `c` too.
    // `b_again`, a second name of `b`, is no function of its own. Catches a call that is left out
    // because a list does not name it, and a second name whose function nobody knows.
    let calls = calls(
        "@b_again = unnamed_addr alias i32 (i32), ptr @b
@all = constant [3 x ptr] [ptr @a, ptr @b_again, ptr @c]
define i32 @a(i32 %0) {
  ret i32 %0
}
define i32 @b(i32 %0) {
  ret i32 %0
}
define i32 @c(i32 %0) {
  ret i32 %0
}
define i32 @caller(ptr %f) {
  %1 = invoke i32 %f(i32 1)
          to label %bb1 unwind label %bb2, !callees !7, !noalias !8
}
!7 = !{ptr @a, ptr @b_again}
",
    );
    assert_eq!(reached(&calls, "caller"), ["a", "b", "c"]);
    assert_eq!(calls.defined.get("b_again").map(String::as_str), Some("b"));
}

#[test]
fn a_call_of_the_kernels_function_reaches_nothing_of_the_module() {
    // Specification 44 §8.5: the kernel's functions lie outside the module, and the bound adds
    // their stack. Two functions make the same call through a pointer: the interface crate's
    // `module::kernel_calls::clock`, and `module::clock`, which counts. `step` has the call's
    // types. Catches a program refused for a recursion because its step function reads the clock.
    let kernel = "_RNvNtNtCs2If8GXIilke_13trust_plc_abi6module12kernel_calls5clock";
    let other = "_RNvNtCs2If8GXIilke_13trust_plc_abi6module5clock";
    let caller = |name: &str| {
        format!("define i32 @{name}(ptr %f, ptr %cx, ptr %n) {{\n  %1 = call i32 %f(ptr %cx, ptr %n)\n  ret i32 %1\n}}\n")
    };
    let llvm = format!(
        "declare i32 @step(ptr, ptr)\n@steps = constant ptr @step\n{}{}",
        caller(kernel),
        caller(other)
    );
    let calls = calls(&llvm);
    assert_eq!(reached(&calls, other), ["step"]);
    assert_eq!(calls.reached.get(kernel), None);
}

#[test]
fn a_call_or_a_function_in_an_unknown_form_refuses_the_module() {
    // Specification 44 §8.5: a call that the build cannot read refuses the module. Catches a
    // callee, a type or a list that a later compiler writes in another way and that is left out.
    let within = |line: &str| format!("define void @caller(ptr %f) {{\n  {line}\n  ret void\n}}\n");
    for (llvm, line) in [
        (within("call void inttoptr (i64 4 to ptr)()"), "inttoptr"),
        (within("%1 = call i32 %f(novel 1)"), "novel"),
        (within("call %f(i32 1)"), "call %f"),
        (within("%1 = call i32* %f(i32 1)"), "i32* %f"),
        (within("%1 = call i32 (ptr, ...) %f(ptr %f)"), "(ptr, ...)"),
        ("declare novel @print(ptr)\n".to_owned(), "@print"),
        ("declare { i32, %pair } @pair(ptr)\n".to_owned(), "@pair"),
        ("declare i32 @of(%pair)\n".to_owned(), "@of"),
    ] {
        let refused = read(&llvm, Target::Armv7)
            .expect_err("the line is unknown")
            .to_string();
        assert!(
            refused.contains("specification 44 §8.5") && refused.contains(line),
            "{refused}"
        );
    }
    // The same function with a call in the known form reads.
    assert!(read(&within("%1 = call i32 %f(i32 1)"), Target::Armv7).is_ok());
}

/// Specification 48 RU-13: a function uses a constant with addresses when it names a constant whose value
/// holds the name of another one or of a function, through a calculation too. `texts` names a table of
/// texts, `through` one that lies behind a second table, and `shifted` a table with an address and an
/// offset. `near` names a table of distances, which are numbers wherever the module lies, `plain` a text
/// alone and `changing` a `static` that changes, which is refused as one. Catches a use that the refusal
/// would not name, and a table that a module may have.
#[test]
fn the_users_of_constants_with_addresses_are_found() {
    let calls = calls(
        "@text = private unnamed_addr constant [4 x i8] c\"idle\", align 1
@table = private unnamed_addr constant <{ ptr, [8 x i8] }> <{ ptr @text, [8 x i8] c\"\\04\\00\\00\\00\\00\\00\\00\\00\" }>, align 8
@outer = internal unnamed_addr constant [1 x ptr] [ptr @table], align 8
@offset = private constant [1 x ptr] [ptr getelementptr inbounds (i8, ptr @text, i64 2)]
@distances = private unnamed_addr constant [1 x i32] [i32 trunc (i64 sub (i64 ptrtoint (ptr @text to i64), i64 ptrtoint (ptr @distances to i64)) to i32)]
@state = internal global ptr @text, align 8
define i64 @texts(i64 %0) {
  %1 = getelementptr inbounds { ptr, i64 }, ptr @table, i64 %0
  ret i64 0
}
define ptr @through() {
  %1 = load ptr, ptr @outer, align 8
  ret ptr %1
}
define ptr @shifted() {
  %1 = load ptr, ptr getelementptr inbounds (i8, ptr @offset, i64 0), align 8
  ret ptr %1
}
define ptr @near(i64 %0) {
  %1 = call ptr @llvm.load.relative.i64(ptr @distances, i64 %0)
  ret ptr %1
}
define i32 @plain() {
  %1 = call i32 @outside(ptr @text)
  ret i32 %1
}
define void @changing() {
  store ptr null, ptr @state, align 8
  ret void
}
declare ptr @llvm.load.relative.i64(ptr, i64)
declare i32 @outside(ptr)
",
    );
    let users: Vec<&str> = calls.address_users.iter().map(String::as_str).collect();
    assert_eq!(users, ["shifted", "texts", "through"]);
    let constants: Vec<&str> = calls.address_constants.iter().map(String::as_str).collect();
    assert_eq!(constants, ["offset", "outer", "table"]);
}
