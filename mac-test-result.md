# Mac test result

Tested repository: sean0407/openiv-interviewer
Tested commit: f9f63d7908037526782059ea4d6808fe4cdd9ddc
Triggering commit: 785a1b2691d1aa460549f2713742dcd745b09e27
Triggering message: mac-test openiv-interviewer f9f63d7908037526782059ea4d6808fe4cdd9ddc

## Step 1

### git rev-parse HEAD
Exit code: 0
Time: 0.017s
Output:
```
f9f63d7908037526782059ea4d6808fe4cdd9ddc
```
test result lines: none
SKIPPED lines: none

### sw_vers
Exit code: 0
Time: 0.022s
Output:
```
ProductName:		macOS
ProductVersion:		26.6.2
BuildVersion:		25G83
```
test result lines: none
SKIPPED lines: none

### xcodebuild -version
Exit code: 0
Time: 0.094s
Output:
```
Xcode 27.2
Build version 27B52
```
test result lines: none
SKIPPED lines: none

## Step 2

### rustup toolchain install 1.101.0 --profile minimal && rustup default 1.101.0
Exit code: 0
Time: 20.002s
test result lines: none
SKIPPED lines: none

## Step 3

### desktop: cargo test --locked --workspace
Exit code: 101
Time: 101.876s

test result lines:
```
test result: ok. 18 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 9.64s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.13s
test result: FAILED. 11 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.10s
```

SKIPPED lines: none

Failed test output:

```
---- the_page_gets_the_state_and_hears_what_changes stdout ----

thread 'the_page_gets_the_state_and_hears_what_changes' (27014) panicked at app/tests/shell.rs:112:60:
called `Result::unwrap()` on an `Err` value: "\"permission_unknown\""
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    the_page_gets_the_state_and_hears_what_changes
```

FAIL
