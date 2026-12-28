# Mac test result

Tested commit: `8adb8dc6f0c04ea3df2e02d8fa8a1cba9287133b`

`uname -s`: Darwin

## Step 1

Command: `git rev-parse HEAD; sw_vers; xcodebuild -version`

Exit code: 0

Time: 0.371s

Output:

```
8adb8dc6f0c04ea3df2e02d8fa8a1cba9287133b
ProductName:		macOS
ProductVersion:		26.6.2
BuildVersion:		25G83
Xcode 27.2
Build version 27B52
```

## Step 2

Command: `rustup toolchain install 1.101.0 --profile minimal && rustup default 1.101.0`

Exit code: 0

Time: 14.238s

## Step 3

Command: `brew install ffmpeg`

Exit code: 0

Time: 33.091s

## Step 4

Command: `cargo test --release --locked -- --test-threads=1` (API override unset)

Exit code: 101

Time: 900.114s

Test result lines:

```
test result: FAILED. 837 passed; 6 failed; 29 ignored; 0 measured; 0 filtered out; finished in 772.92s
```

Failed tests:

```
---- interview::tests::a_failing_picture_doesnt_cost_the_question stdout ----
rec: interview: Claude refused (529)
rec: interview: Claude refused (529)

thread 'interview::tests::a_failing_picture_doesnt_cost_the_question' (42318) panicked at src/interview/mod.rs:1418:9:
assertion `left == right` failed
  left: [true, true]
 right: [true, true, false]

---- interview::tests::a_question_brings_points_from_the_cards stdout ----

thread 'interview::tests::a_question_brings_points_from_the_cards' (42926) panicked at src/interview/mod.rs:1222:13:
Shown { ai: Ready, thinking: false, answer: None, cost: 0.0, month: 0.0, warn: false, private: false, free: false, offer: No }

thread '<unnamed>' (42930) panicked at src/interview/ear.rs:712:43:
called `Result::unwrap()` on an `Err` value: PoisonError { .. }

---- interview::tests::an_answer_cut_short_counts_in_full stdout ----

thread 'interview::tests::an_answer_cut_short_counts_in_full' (43665) panicked at src/interview/mod.rs:1222:13:
Shown { ai: Ready, thinking: false, answer: None, cost: 0.0, month: 0.0, warn: false, private: false, free: false, offer: No }

thread '<unnamed>' (43668) panicked at src/interview/look.rs:280:36:
called `Result::unwrap()` on an `Err` value: PoisonError { .. }

thread '<unnamed>' (43669) panicked at src/interview/ear.rs:712:43:
called `Result::unwrap()` on an `Err` value: PoisonError { .. }

thread '<unnamed>' (43667) panicked at src/interview/coach.rs:1702:28:
called `Result::unwrap()` on an `Err` value: PoisonError { .. }

---- interview::tests::nothing_is_sent_without_consent_or_beyond_the_limit stdout ----

thread 'interview::tests::nothing_is_sent_without_consent_or_beyond_the_limit' (44783) panicked at src/interview/mod.rs:1512:13:
assertion `left == right` failed: the text goes on
  left: ""
 right: "你怎麼處理幻覺"

thread '<unnamed>' (44785) panicked at src/interview/ear.rs:712:43:
called `Result::unwrap()` on an `Err` value: PoisonError { .. }

---- interview::tests::talk_after_a_question_isnt_asked_about_over_and_over stdout ----

thread 'interview::tests::talk_after_a_question_isnt_asked_about_over_and_over' (44864) panicked at src/interview/mod.rs:1496:9:
assertion `left == right` failed
  left: 0
 right: 3

---- interview::tests::when_claude_fails_the_interview_goes_on stdout ----

thread 'interview::tests::when_claude_fails_the_interview_goes_on' (45670) panicked at src/interview/mod.rs:1222:13:
Shown { ai: Ready, thinking: false, answer: None, cost: 0.0, month: 0.0, warn: false, private: false, free: false, offer: No }

thread '<unnamed>' (45674) panicked at src/interview/ear.rs:712:43:
called `Result::unwrap()` on an `Err` value: PoisonError { .. }
```

## Step 5

Command: `cargo test --release --locked -- --test-threads=1` (API override set to the example HTTPS URL)

Exit code: 101

Time: 800.28s

Test result lines:

```
test result: FAILED. 834 passed; 6 failed; 32 ignored; 0 measured; 0 filtered out; finished in 761.95s
```

Failed tests:

```
---- interview::tests::a_failing_picture_doesnt_cost_the_question stdout ----
rec: interview: Claude refused (529)
rec: interview: Claude refused (529)

thread 'interview::tests::a_failing_picture_doesnt_cost_the_question' (63555) panicked at src/interview/mod.rs:1418:9:
assertion `left == right` failed
  left: [true, true]
 right: [true, true, false]

---- interview::tests::a_question_brings_points_from_the_cards stdout ----

thread 'interview::tests::a_question_brings_points_from_the_cards' (64310) panicked at src/interview/mod.rs:1222:13:
Shown { ai: Ready, thinking: false, answer: None, cost: 0.0, month: 0.0, warn: false, private: false, free: false, offer: No }

thread '<unnamed>' (64314) panicked at src/interview/ear.rs:712:43:
called `Result::unwrap()` on an `Err` value: PoisonError { .. }

---- interview::tests::an_answer_cut_short_counts_in_full stdout ----

thread 'interview::tests::an_answer_cut_short_counts_in_full' (65121) panicked at src/interview/mod.rs:1222:13:
Shown { ai: Ready, thinking: false, answer: None, cost: 0.0, month: 0.0, warn: false, private: false, free: false, offer: No }

thread '<unnamed>' (65126) panicked at src/interview/ear.rs:712:43:
called `Result::unwrap()` on an `Err` value: PoisonError { .. }

---- interview::tests::nothing_is_sent_without_consent_or_beyond_the_limit stdout ----

thread 'interview::tests::nothing_is_sent_without_consent_or_beyond_the_limit' (65996) panicked at src/interview/mod.rs:1512:13:
assertion `left == right` failed: the text goes on
  left: ""
 right: "你怎麼處理幻覺"

thread '<unnamed>' (65998) panicked at src/interview/ear.rs:712:43:
called `Result::unwrap()` on an `Err` value: PoisonError { .. }

---- interview::tests::talk_after_a_question_isnt_asked_about_over_and_over stdout ----

thread 'interview::tests::talk_after_a_question_isnt_asked_about_over_and_over' (66061) panicked at src/interview/mod.rs:1496:9:
assertion `left == right` failed
  left: 0
 right: 3

---- interview::tests::when_claude_fails_the_interview_goes_on stdout ----

thread 'interview::tests::when_claude_fails_the_interview_goes_on' (66576) panicked at src/interview/mod.rs:1222:13:
Shown { ai: Ready, thinking: false, answer: None, cost: 0.0, month: 0.0, warn: false, private: false, free: false, offer: No }

thread '<unnamed>' (66580) panicked at src/interview/ear.rs:712:43:
called `Result::unwrap()` on an `Err` value: PoisonError { .. }

thread '<unnamed>' (66578) panicked at src/interview/coach.rs:1702:28:
called `Result::unwrap()` on an `Err` value: PoisonError { .. }
```

## Step 6

Command: `scripts/build-app.sh` (API override unset)

Exit code: 0

Time: 24.856s

FAIL
