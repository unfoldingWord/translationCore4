# Ruling: BT Servant is the helps in chat form, and its client is a third network client

- Asked: 2026-12-04, in the session that wrote the children of epic #651, and 2026-12-10, in the
  session that defined them. tC4 had no client for BT Servant, unfoldingWord's chatbot on its
  translation resources. `AGENTS.md` allowed network access only in `tc-door43` and
  `tc-resources`, and `docs/VISION.md` does not name BT Servant.
- Answered: 2026-12-04, the owner: BT Servant is what 4.2.0 is for; a new crate holds its
  client, and a ruling amends the network rule to name it. 2026-12-10, the owner: "BT Servant is
  just the same helps (TW,TN,TQ, ULT, UST, etc. but in chat form)", so the vision needs no
  change.

## The rules

1. **BT Servant is the helps a translator already has, asked in chat.** It serves V4, "Keep
   resources explicit" (`docs/VISION.md`), beside V7 and V2. `docs/VISION.md` does not change.
2. **It is optional and read-only.** It never writes the translation, a check decision, an
   alignment or a comment. Every other part of the app works without it, and a build without
   its key says so and works.
3. **A third network client.** A new crate, `tc-bts`, will hold the BT Servant client; #1115
   adds it. `AGENTS.md` names it in the network rule now. It works only behind the app's
   internet switch, and its tests use a local fake server.
4. **One network gate still.** `tc-bts` sends through `tc-door43`'s HTTP layer, as
   `tc-resources` does. No crate but `tc-door43` depends on a network library
   (INV-ONE-NETWORK-GATE, `crates/tc-arch/tests/architecture.rs`); the two tests of that rule
   do not change. The same file's table of crates gains a row for `tc-bts` in #1115.
5. **What leaves the computer** is the question, the place it is about (a verse, or a story
   frame), the history of that conversation, and an id for the installation that names nobody.
   The verse's source text, the translator's draft and the Door43 name are never sent.
6. **The person is told first.** A question is sent only after the person has seen what is sent,
   and that BT Servant keeps it, and said yes: in the internet question when the internet is
   off, and once for each installation when it is already on. At most one dialog for a question.
   One case asks twice, as for every destination (`docs/APP-DESIGN.md` §5.6, rule 3): the
   switch went off between the yes and the send. The app's words never promise that BT Servant
   forgets a question.
7. **Conversations stay on this computer**, in app data, never in the project. They do not sync,
   they are not in History, and they do not travel in an exchange file.

## Changes

`AGENTS.md` ("The rules that protect translators' work", the network rule). The journey is J33 in
`docs/JOURNEYS.md`, pending on #1116 in `parity/app/journeys/coverage.json`; the coverage check
(`parity/app/journeys/coverage.test.mjs`) now takes an issue number as a pending marker, and
the "Proof" rule of `docs/JOURNEYS.md` says so. `docs/ARCHITECTURE.md` and `docs/STORAGE.md`
change with the code, in #1115 and #1117. The
work is epic #651: #1115 (the client), #1117 (conversations), #1052 (the tab row) and #1116
(the tab).

## Effect for translators

Nothing until 4.2.0. From then, a translator can ask a question about the verse or story frame
in front of them, in the helps panel, without leaving translationCore. Nothing is sent until
they have seen what is sent and said yes, and their translation is never sent.
