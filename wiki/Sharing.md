# Sharing

You can give someone what you set up in AppyTappy, so they don't have to draw
it again: a whole application with its values and automations, one value, one
reference, or everything at once. They import the file in their own AppyTappy
Setup.

## Export

Each export saves one zip file where you pick. Nothing is sent anywhere.

- **An application.** Select **Export** on its row on the
  [Applications](Applications.md) page. The file holds how AppyTappy finds the
  application, its values and references, the automations that watch its
  values, and the pictures they use.
- **A value.** Select **Export** on its row on the [Values](Values.md) page.
  The file holds the value, the [references](References.md) it reads with,
  the automations that watch it, and how AppyTappy finds its application.
- **A reference.** Select **Export** on its row on the
  [References](References.md) page. The file holds the reference, the
  pictures it learned from, and how AppyTappy finds its application.
- **Everything.** Select **Export everything** on the
  [Settings](Settings.md#share) page. The file holds each of your
  applications, with its values and references, and your automations. An
  application that AppyTappy can't read stays out, with the automations that
  watch it.

In the dialog, select **Save file** and pick where to save it. If the export
fails, it leaves no file where you picked, not even one you chose to replace.

The file says which build of the application the values were
[checked against](Values.md#when-an-application-updates) and how they were
made. Your picture-in-picture settings stay out of it.

The export dialog names the [automations](Automations.md) the file holds. An
automation stays out when it clicks in an application the file doesn't hold,
or when it can't run with what the file holds, such as when the picture it
clicks on is gone. The dialog lists each one that stays out with the reason.
An automation can go in the file while your own anti-cheat setting stops it
from running, since whoever imports it sets the anti-cheat for their copy. A
reference's file holds no automation.

> [!NOTE]
> The pictures show parts of the application's window, and the file holds the
> window title AppyTappy looks for. The automations hold the full path of each
> program, file, and sound they open or play. Look at these before you share a
> file made on a window that shows something private.

## Import

Select **Import** on the Applications, Values, or References page, or on the
Settings page, and pick a file that someone exported. AppyTappy Setup shows
what the file holds for each application in it: how the window is found, the
values and references, the build the values were checked against, and how
they were made. Under **Automations**, it lists each automation in the file:
when it runs, each action, and what it does afterwards. Then choose what to do
with each application, and select **Import**.

- **Add to** one of your applications. When you have an application for the
  same program, the file's values and references are added to it at first.
  Its window settings and [anti-cheat](Applications.md#anti-cheat) stay as you
  set them. A value or a reference whose name you use already gets a number
  after it, such as `Health 2`. The added values count as checked against the
  build your application's values were checked against, or the build in the
  file when your application has no values yet, so check that they read right
  on the Values page.
- **A new application.** Pick this under **Add to**, or it is the only choice
  when you have no application for the same program. Give the application a
  name and set its anti-cheat.

An import never replaces anything you have, and it saves all of the file or
nothing. Each imported [automation](Automations.md) is turned off, so it does
nothing until you turn it on on the Automations page. Read what it presses,
clicks, opens, and plays first: it acts on your computer as it did on the
computer it came from. An automation whose name you use already gets a number
after it. One that presses keys or clicks runs only once its application's
anti-cheat is **None**, and the Automations page says so until then. The Values and References pages say
under each imported value and reference which file it was imported from, as
[How a value was made](Values.md#how-a-value-was-made) describes.

The file never sets the anti-cheat of a new application for you, because a
file from someone else could say **None** for an application that has
anti-cheat. The menu starts on what the file says, or on **Not set** when the
file says **None**, and **None** applies only when you pick it yourself.

The values were drawn on someone else's copy of the application. If you run
another build, the **Values** page
[says so](Values.md#when-an-application-updates), and you can check there
that each value still reads right on your screen.

AppyTappy imports a file only when it can read all of it: a file made by
another version of AppyTappy, a file that lacks one of its pictures, or one
with a value that can't be read or an automation that can't run is refused
with the reason, and nothing is imported. A file can be up to 16 MB, and its pictures together can hold as
many pixels as one picture of 7680 by 4320, the whole screen of an 8K
display: four whole windows at 4K fill it. **Export** refuses what would make
a larger file, and says what to change: draw smaller regions or fewer states
or fixes, or export less at once.
