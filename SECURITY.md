# Security

## Reporting a vulnerability

Report it privately through GitHub: open the repository's **Security** tab and choose
**Report a vulnerability**
([new advisory](https://github.com/BennyGodwinM/manifold/security/advisories/new)). Please do
not open a public issue for it.

Say which version or commit you used, what happens, and how to reproduce it. Attach the file if
a file triggers it. There is no bug bounty and no promised response time. Fixes go into the next
release; only the latest version is supported.

## Opening a `.mfd` file you do not trust

The rule the code is held to: opening a file never runs code, and never touches paths outside
the document's folder without you asking.

**What it cannot do**

- Run code. A `.mfd` file holds data only: no scripts, macros or plug-ins.
- Refer to files by absolute path, drive or network path, a `..` path leading out of the
  product's folder, or a Windows device name. Such references are refused.
- Make the program allocate from a made-up length: declared lengths are checked against the
  real file size first, and decoded sections are limited to 1 GiB.

**What it can do**

- A product reads the part and product files it refers to inside its own folder and the folders
  below it.
- The path check is on the text of the path. Symbolic links are **not** inspected, so a link
  inside that folder can lead outside it.
- A large but valid file can use a lot of memory and time, up to the limits (for example
  1,000,000 instances in a product).
- A recovery journal (`name.mfd.recover`) that arrives beside a file is offered as unsaved
  work. It is loaded only if you choose to recover it.

A damaged or hostile file should be refused with a message. A crash, a hang or unbounded memory
use while opening one is a security bug; please report it.

## Scripts are different

A script passed to `--script` or `--run` runs commands with your permissions, including opening
files and saving over them at any path you can write. Read a script before running it.

## Logs and crash reports

They stay on your computer. They can contain file paths, so read them before sharing.
