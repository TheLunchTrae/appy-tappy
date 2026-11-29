# Rules

A rule says when AppyTappy acts on an application and which
[actions](Actions.md) it runs. The types live in
`appytappy-config` (`crates/config/src/rule.rs` and
`crates/config/src/signal.rs`), and the evaluator lives in `appytappy-engine`.
Each enabled automation in the setup app's automations file that passes the
setup app's and the runtime's checks becomes one rule.
[Saved files](Setup-app.md#saved-files) describes the file, which holds one
comparison per automation and no all or any groups.

A rule has a condition, the actions to run in order, a cooldown, and an undo:
the steps to run in order when it is released, which can be none.

## Signals and conditions

A signal value is a finite number, a flag (yes or no), or a state: one of the
names a state check gives its looks, or `none`. Sources produce the values; a
non-finite reading, such as NaN, is not a value.

A condition tests the application's current signal values:

- A **comparison** relates one signal to a value: below, at most, equals, not
  equals, at least, or above. Flags and states support only equals and not
  equals, and states compare by exact name.
- An **all** group holds when every condition in it holds, and an **any**
  group holds when at least one does. Conditions nest up to eight levels,
  counting the comparison.

A comparison on a signal with no value yet, or with a value of the other
type, does not hold. A signal with no value is also unknown: an all group with
an unknown condition and no false one is unknown, and so is an any group with
an unknown condition and no true one. A check that stops reading makes its
value unknown until it reads again. The runtime forgets all of an application's
values when it loses sight of its window. A rule can fire only when its condition
is known to hold, and a rule that fired is released only once its condition
has been known to be false for the release hold.

## Firing

A rule fires when its condition starts to hold. A threshold crossing, such as
"a bar's fill reaches 90%", is a condition that becomes true. If the first
values a session reads already make the condition hold, the rule fires then,
so attaching after the value got there still fires.

A rule that fired may fire again once it is released: when a progress bar
empties and starts over, the drop re-arms the rule for the next time it
fills. A rule is released once its condition has been known to be false
without a break for its release hold (`Rule::release`), which each automation
sets from 0.1 to 3 seconds and which is 1 second unless it says otherwise
(`MIN_RELEASE`, `MAX_RELEASE`, and `DEFAULT_RELEASE` in
`crates/config/src/rule.rs`). A reading that holds again, or that cannot be read,
during the hold starts it over, so a value that flickers across its target
neither runs the undo nor fires again on each flicker. A rule never re-arms
while its own condition holds, so it fires once for each stretch of holding.

Every rule also has a **cooldown**: after it fires, it cannot fire again until
the cooldown has passed. A rule held back by its cooldown stays armed, and if
its condition still holds when the cooldown ends, it fires then, even when no
new value arrives. The cooldown only limits firing again: there is no hold
before firing, so a rule fires on the first value that makes its condition
hold.

## Undo

A rule's undo runs when the rule is released: after the release hold, and,
for every rule that fired and has not been released yet, when the session
stops, whether or not its condition still holds. Each step is one of:

- **Put back**, which restores what the rule's actions changed that can be
  restored, such as setting the volume back
  ([Putting back](Actions.md#putting-back)). A rule whose actions change
  nothing that can be put back, such as one that only skips tracks, cannot
  put back.
- **An action**, from the same set as the rule's actions, such as a key
  press that turns something off again. What it changes stays: no release
  undoes it.

The steps run in order, and an empty undo runs nothing. A rule with no undo is
still released, which only re-arms it.

## Evaluation

The engine evaluates rules on new values, and on a timer only for the end of a
cooldown. The runtime's owner thread keeps one session per application whose
automations run. A session starts with every rule armed and no signal values,
when the application starts, when automations are turned on, or when a reload
changes what the application runs. It applies every change from the same
captured frame before evaluating the rules, so the rules see one set of
readings. The evaluation uses the frame's time to decide which rules to
release, fire, or hold back during their cooldown. Releases come first,
then fires, each in rule order, so an undo never undoes a change that
another rule makes for the same value. A held rule runs nothing; the runtime trace records it
([Trace](Trace.md)).

A value that holds still sends no new sample, so a rule that its cooldown held
back, or one waiting out its release hold, could wait forever. A session
therefore reports when the next such rule is due (`Session::next_due`): the
time its cooldown ends, for a rule that is armed and whose condition holds on
the values recorded, or the time its release hold ends, for a rule that fired
and whose condition is false. If the owner thread is idle, it checks those
rules at the deadline (`Session::recheck`). If it
is busy when the deadline passes, it rechecks after the events already in its
queue, so an unreadable or changed value can invalidate the condition first.

A session stops when the application exits, when automations are turned off,
or when a reload changes what the application runs. Stopping releases every
rule that fired and has an undo at once, without waiting out the release
hold.

## Example

`Player.exe` stands for whichever app plays the audio. A number in a region of
the window reaches a threshold: pause the music while it is at 90 or more.

```text
when:     progress at least 90
actions:  pause Player.exe
cooldown: none
release:  1 second
undo:     put back (resume once the number stays below 90 for the release, or the session stops)
```
