# The enforcement funnel

**Answers:** how every bug, function and feature is built and reviewed. **Wins over:** nothing;
it is the method `AGENTS.md` and `CONTRIBUTING.md` require. **Does not cover:** how an issue is
filed or a pull request lands (`CONTRIBUTING.md`).

Owner's instruction from early in the rebuild. Every change goes through four layers, from the
top down. **Spend the most effort at the top.** Use a lower layer only for what the layers above
it cannot carry.

1. **Code.** Make the wrong thing impossible: simpler functions, types that encode invariants,
   one entry point per job, explicit state models.
2. **Checks.** Catch automatically what code cannot prevent: tests, lints, type checks, CI,
   scripted runs of the real app. Each check is deterministic, fast, tests behavior, and names the
   invariant it guards when it fails.
3. **Prose.** A short comment or one line in a document, only for context that code and checks
   cannot carry.
4. **Human.** Product direction, risk, real ambiguity: the owner decides.

A fix that is only a test is a fix at the second layer. It is allowed only when the pull request
says why no type or structure can carry the rule.

## 1. The funnel section

An issue for planned work, and every pull request, has a `## Funnel` section. Fill it before you
write product code; a reviewer reads it first.

```markdown
## Funnel

- **Journey and promise:** Jn (docs/JOURNEYS.md), Pn (docs/PLAN.md)
- **Invariants** (one sentence each; reuse the name in tests and messages):
  - INV-<NAME>: <the rule that must always hold>
- **Wrong states** this work could create, or that exist today:
  - <state> (how a translator would meet it)
- **Code** (make them impossible):
  - Types: <newtype / enum / state machine / private constructor / capability token>
  - One entry point: <the single function every caller goes through>
  - Removed: <duplicates, flags, old paths this work deletes>
  - Left to checks, and why a type cannot carry it: <rule: reason>
- **Checks** (catch the rest):
  - <test name, named after the invariant> in <file>; kind: unit | property | model | crash |
    count | contract | journey | lint | architecture
  - Proof it can fail: <the mutation or the reverted fix, and the failure it printed>
- **Prose** (only if needed): <file: the one non-obvious reason>
- **Human** (only if needed): <question, options and their effect on translators,
  recommendation, ruling file once answered>
```

## 2. How a bug goes through the funnel

1. **Trace it from a screen.** If a screen can send the sequence, write a test through the public
   API that fails today, named after the invariant it breaks
   (`a_save_never_erases_a_newer_draft_of_its_field`, not `test_bug_123`). The test drives the
   API, but reach is decided at the screens. If no screen can send it (a modal covers the button,
   the button is disabled, leaving the step cancels it), it is a dormant fault: do steps 2 and 3
   for it once, then stop. Write no test for it, add no guard for each pair of calls, and ask the
   owner nothing. Work on a journey a translator can walk comes first.
2. **Ask what structure allowed it.** Was a state representable that should not be? Did a second
   path skip the rule? Did a flag stand in for a state? Was an error matched with a wildcard?
3. **Fix the structure first**, so the bug cannot be written again: reuse the working code that
   does the same job, change the type (a state machine, a reducer, a type that cannot hold the
   state), remove the second path, or turn flags into an enum (`CONTRIBUTING.md` "Fix a bug").
   For a dormant fault, build the structure only when it is small and local. When it is large,
   file one issue in a later milestone, and say in one line, where the code relies on it, what
   protects the state today.
4. **Prove the test can fail.** Put the bug back (a mutation, or a revert of the fix), show the
   test fails with a message that names the invariant, and paste the failure into the pull
   request.
5. **Look for its siblings.** Fix the same defect in the same files in this pull request; file an
   issue for each of the others.

## 3. How a feature goes through the funnel

1. **Name its journey and invariants** before any code (`docs/JOURNEYS.md`).
2. **Find the structure it should use.** If you are about to write a loop, a flag or a parser
   that already exists, stop and reuse it (`graft ask`, `grep`).
3. **Model decisions about a translator's work as a typed state machine** (§4), proved by a
   model-based property test that includes crashes and restarts.
   `crates/tc-store/src/ledger.rs` is the example to copy.
4. **Write the checks** that prove the invariants, and make sure they run in CI.
5. **Port tC4's behavior and its known bugs' tests.** `docs/TC4-ISSUES.md` lists the tC4 issues
   an area carries. Each becomes a test that fails first.

## 4. The Code layer: patterns this repository uses

The rules live in [AGENTS.md, Code](../AGENTS.md#code). These are examples to copy:

| Pattern | Example |
|---|---|
| Typed state machine | `crates/tc-store/src/ledger.rs`; `crates/tc-api/src/model/draft.rs` |
| Newtype | `BookId`, `ActorId`, `OpId`, `ChapterNo`, `VerseNo` in `tc-core` |
| Enum | `KeepPhase` in `crates/tc-ui/src/app/review.rs` |
| One entry point | `ProjectHandle::submit` (`crates/tc-store/src/handle.rs`); `tc_store::atomic_write`; `run_net` (`crates/tc-ui/src/app/web/app_ctx.rs`) |
| Boundary parser | `tc-usfm`; `tc-api` wire types refuse unknown keys |
| Pure core | `tc-journal`'s fold; `tc-check`; `tc-align`; `tc-export` |

Use a capability token when only some code may do something, such as writing a project or using
the network (`WriteCap`).
Use exhaustive matches without wildcards to classify errors, refusals and outcomes
(`crates/tc-ui/src/app/save/classify.rs`).

## 5. The Checks layer

### Rules for every check

- **Deterministic.** No wall-clock assertions: inject a clock or use paused time. No
  sleep-then-assert: wait on a signal. A random test prints its seed so a failure can be rerun;
  long and many-seed variants run in the nightly job.
- **Fast.** A test still running after 60 s is named SLOW and after 5 minutes is stopped
  (`.config/nextest.toml`); a browser journey stops after 2 minutes. Long variants go to the
  nightly job.
- **Behavior, not implementation.** Follow [AGENTS.md, Tests](../AGENTS.md#tests); a test fails
  only when the behavior it names breaks.
- **Names the invariant.** The test's name is the invariant. Its failure message starts with
  `INV-<NAME>:` or the test name, then says what broke and where. A clippy lint names its
  invariant in the comment above it in `Cargo.toml`. One name per rule: `grep -rn "INV-<NAME>"`
  before you make a new one.
- **Runs in CI.** A check that runs only on someone's machine is a note, not a check.

### Kinds of check

| Kind | Use for | Where it lives |
|---|---|---|
| Unit test through the public API | One rule of one module | `crates/<crate>/tests/` |
| Property test (`proptest`) | Parsers (round trip), merges (convergence, no loss) | `tests/properties.rs` per crate |
| Model-based property test | Every typed state machine, with crashes and restarts | `crates/tc-store/tests/store/model.rs` |
| Crash injection | Every write point of save, sync, import, checkpoint (P4) | `crates/tc-store/tests/store/crash.rs` |
| Operation count | Interactive actions cost what they touch (`docs/PERFORMANCE.md`) | `crates/tc-app/tests/op_counts/` |
| Contract test | A seam with two implementations (fake and real) | `crates/tc-app/tests/store_contract.rs` |
| Journey | A journey end to end in the real app (P1) | `parity/app/journeys/*.test.mjs`, mapped in `coverage.json` |
| Design-system test | tC4's design system is the app's, byte for byte (P7) | `crates/tc-ui/tests/vendored_assets.rs` |
| Lint | How code is written | `clippy.toml`, `[workspace.lints]` |
| Architecture test | Crate edges, I/O and network boundaries | `crates/tc-arch` |
| Claim test | A document's claim that a test or a file exists | `scripts/tools/claims.test.mjs`, `scripts/tools/docs.test.mjs` |

### Invariants the repository already checks

Run `rg -n 'INV-' crates scripts parity Cargo.toml clippy.toml` from the repository root to
find invariant names and their checks. This searches the source; it is not a list of passing
checks. Run [the gates](../scripts/gates.sh) for that (`--list` lists their steps).

### Where the checks are strongest

Rigor is highest wherever a mistake loses a translator's work or locks in a format: the journal
and the merge; storage and crash recovery; sync and USB exchange; import; the Burrito writer.
These parts get property tests, crash-injection tests and an adversarial review by several
models before they merge. Screens get end-to-end journeys, and the design system is checked against tC4's files (P7).
Resource parsers get tests against real fixtures from tC4, Door43 and Aquifer.

## 6. The Prose layer

- For comments, follow [AGENTS.md, Code](../AGENTS.md#code).
- A rule goes in `AGENTS.md` only when no check can hold it, and then in one line.
- For decisions and evidence, follow [CONTRIBUTING.md, Where knowledge goes](../CONTRIBUTING.md#where-knowledge-goes)
  and [Evidence](../CONTRIBUTING.md#evidence). Issues and pull requests are not proof: checks are.

## 7. The Human layer

Follow [CONTRIBUTING.md, Ask the owner](../CONTRIBUTING.md#ask-the-owner).
Record the answer through [The loop, step 7](../CONTRIBUTING.md#the-loop).

## 8. The review gate

A reviewer reads the funnel section first and asks, in order:

1. **Code.** Would a type, an enum, a single entry point or a deletion make the defect
   impossible? A fix that is only a test says why no structure can carry the rule. A missing
   structural fix where one was possible is a major finding.
2. **Checks.** Is there a test named after each invariant, shown to fail without the fix, run in
   CI, deterministic and inside the time limits?
3. **Reach.** Can a screen send every scenario? A dormant fault gets §2 steps 2 and 3 once, and
   nothing more.
4. **Siblings.** Was the same pattern searched for elsewhere?
5. **No loss.** For a change that touches a translator's saved work: the three verification
   lenses (`docs/GLOSSARY.md`) and a model test with crashes and restarts.
6. **Prose and Human.** Does the change follow §6 and §7?

Findings are triaged by the rules in `CONTRIBUTING.md`, "Review findings".
