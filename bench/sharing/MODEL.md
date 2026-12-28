# The model of sharing

[model.py](model.py) is sharing without the program: computers with a database and a folder, and ways between them, in
one file of Python. It is there to find out whether the rules in [docs/SHARING.md](../../docs/SHARING.md) are right, and
whether each of them is needed. Whether the program follows them, the tests in `src/share/tests/` check.

```sh
python3 bench/sharing/model.py              # the named cases and 300 random histories, a few seconds
python3 bench/sharing/model.py 10000 0      # 10,000 histories, from seed 0
```

## What it checks

After **every** step, on every way:

- What was in the folder of a computer is still in it, in that version or a later one. If nobody writes to that folder
  any more, it is in another one there.

At the end, when all ways work and everybody has had time:

- All computers have the same.
- Nothing that was erased or cut out is on any way.
- Nobody writes any more.

## What can happen in it

Three computers share over two ways. Each way is a plain one, which sometimes shows an old list, or a cloud folder,
where every change arrives late and in any order. In 150 random steps somebody writes, erases or cuts something out, a
computer does a small part of its round, stops in the middle, has a full disk or a wrong clock, comes from a backup of
its folder, its database or both, leaves a way or comes back, is removed or added. A way does not answer, or somebody
deletes or damages a file there.

## Each rule is needed

Each rule can be taken out. Then its case has to fail, or the model says `NOT NEEDED`. The last column says how many of
1,000 random histories fail without the rule. Where that is 0, only the named case shows why the rule is there.

| Without this rule | goes wrong | random |
|---|---|---:|
| No name is used twice | An old list shows a file that was deleted, and the new one with the same name is taken for it | 260 |
| Whoever comes back to a way begins another folder | Another computer clears the old one while its owner writes there again | 283 |
| A goodbye is never deleted | A cloud brings more files later, and nobody knows that they can go | 0 |
| A goodbye is the last word in its folder | The clock was wrong, another report looks newer, and the folder stays for ever | 0 |
| Nothing is deleted while a record is in no file of ours | The disk is full, and the only file with a record goes | 238 |
| What may go is decided at one moment, after the list | Somebody erases something between the two | 236 |
| Nothing is deleted before all of our files are there | A way lost the new file, and the old one goes | 0 |
| Nothing is deleted that was not read | After a backup came back, what only our folder on the way had goes | 249 |
| Our own folder on a way is read too | The same, and it never comes back | 4 |
| In a cloud folder our files have to be there for an hour first | The deletion arrives before the new file | 41 |
| That hour is for what was ours when it began | Somebody works all day, the hour begins again and again, and an erased text stays | 151 |
| The hour is measured with a clock that nobody can set | Somebody sets the clock, and the hour is over at once | 0 |
| A file of ours with a text that was erased or cut goes at once | The text stays as long as the rest of its file is still right | 469 |
| Files that are more than half full are not combined | The same records are written again and again | 0 |
| A file in our folder that the database does not know is read before it goes | The database came from a backup, and what was newer is lost | 0 |
| After a backup came back, all our files get new names | A name that was deleted since is used again, and an old list shows it | 0 |
| A computer stops when somebody else writes in its name | Its disk was copied, and the two undo each other's work for ever | 0 |
| What could not be read is tried again | A list of computers was damaged for a moment, and one computer never hears of it | 1 |

30,000 random histories with all rules pass (seeds 0 to 29,999, 27 December 2026).

## What it does not show

- **Keys and signatures.** Nobody lies in the model. That a removed computer opens nothing new, and that a wrong file is
  not believed, only the tests check.
- **Two owners.** Only one computer makes lists of computers. Taking over with the words, and two lists beside each
  other, are in the random tests of the program.
- **A cloud that takes no files.** Here a cloud folder is up to date within the hour. A cloud drive that is full, and still
  brings deletions, is in the random tests of the program.
- **When it deletes.** The program waits with that in a pass that read something new. The model does not, and it is
  right all the same.
- **A file that is damaged but has its old size.** Here its writer always sees that. In a cloud folder the program does
  not.
- **Numbers of its own.** An "hour" is 60 steps of a clock, a full file has 4 records, and more than 3 small ones are
  combined.

Three things are left out because they do go wrong. SHARING.md names them under *Limits we accept*:

- Somebody deletes or damages a goodbye. Then nobody knows that the folder can go.
- A computer comes from a backup that does not know one of its folders, and never goes back to that way.
- The clock of a computer was set back, it comes from a backup, and a cloud brings its reports late. Then it can take
  itself for a copy, and stops.
