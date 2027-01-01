# Sharing over real places

28 December 2026, with commit 944abce.
`bench/sharing/run.sh github | s3` runs `examples/sharing.rs`: two computers, each with its own home in a temporary
folder, share 5,000 made-up messages (2.9 MB of text) over a real place. They pair, send notes, erase a message, the
first removes the second, and a third brings everything back with the 24 words. After each step the script checks that the
records are the same, that the erased text is gone, and that the removed computer reads nothing new.

| | GitHub, private repository | Folder on the same disk | S3 server on the same Mac |
|---|---|---|---|
| A round with nothing new | 0.44 s (0.41 to 0.76) | under 0.01 s | under 0.01 s |
| A round that sends one new note | 2.03 s (1.80 to 2.29) | 0.02 s (0.02 to 0.02) | 0.01 s (0.01 to 0.01) |
| A round that gets it and writes it into its own folder | 2.98 s (2.73 to 3.32) | 0.02 s (0.02 to 0.02) | 0.02 s (0.01 to 0.02) |
| Checking and adding the place | 6.33 s | 0.04 s | 0.04 s |
| First round, which publishes everything | 2.87 s | 0.14 s | 0.14 s |
| Joining, until both show the numbers | 8.4 s | 2.0 s | 4.0 s |
| Then, until the new computer has everything | 25.1 s | 4.3 s | 4.3 s |
| A round that erases one message, and so writes its file again | 4.68 s | 0.12 s | 0.13 s |
| Recovery with the 24 words | 31.1 s | 1.1 s | 1.0 s |

The first three rows are the median of 15 rounds, with the fastest and the slowest. The others are one run each, and over
GitHub they differ from run to run: in two runs on the day before, with older versions, it took 36.7 and 26.0 s until the
new computer had everything, 5.94 and 9.40 s for the erasure, and 25.8 and 35.4 s for the recovery.

**Space.** After the first round the folder holds 1.28 MB: one file with all records, the list of computers and a report.
Each computer keeps a whole copy, so two hold twice that. At the end the folder has 5.21 MB, because in a folder that
could be a cloud's, files that were replaced stay for an hour. That they go then is tested, but not in this run.

**A second place** spreads by itself: with a folder as the first way and GitHub added on one computer, both used GitHub
after 18.5 s. Each of them first checks the repository, which took 6.33 s above. On the day before, a first try ended
because GitHub did not answer.

**Beside the design before**, measured in the same way on the day before, most of it takes longer over GitHub: 2.98 s
instead of 2.44 s to get a note, 25.1 s instead of 18.6 s until a new computer has everything, and 31.1 s instead of
11.7 s for the recovery. Each computer now writes a copy of its own. A round with nothing new takes 0.44 s instead of
0.65 s.

## Random histories, and which known faults they find

`CASES=100 cargo test --release --lib share::tests::random` runs the whole program, with its database, files and
encryption, through random histories. Three computers write, erase, share, stop in the middle, come back from backups,
remove each other and take over, while disks and cloud drives are full and clocks are wrong. After each step nothing
that was in a folder may be missing, and at the end all computers must have the same. Seven tests differ in who uses
which place, two of them with imitated cloud folders. An eighth begins with two takeovers apart from each other. A ninth
looks only at the lists of members, and does twice as many.

The last run, with commit 3489533, was 18,000 histories: 2,000 in each of the seven arrangements, 2,000 after two
takeovers and 2,000 about lists. 17,900 of them passed at once. In the last hundred, one failed because of the check: it
asked for a key in a new list that the list before did not have any more, as docs/SHARING.md allows. With the check
mended, this hundred passed too, and that history ran 60 times to its end: every text was readable on all three
computers.

Two earlier runs had found faults of the program. The first one stopped after about 3,500 histories: two computers had
taken over apart from each other, and one of them had left a place. When they were together again, nobody cleared its
old folder there, so a text that was erased after that stayed in an encrypted file. After the repair, 18,000 histories
passed with commit 944abce. Then the first run on GitHub's computers found another fault, after 13 histories. A computer
that had left a place came back from a backup from before that, and could not open its own goodbye there. It kept showing
its lists in the folder that it had left, and the others kept deleting them. Nothing was lost, but it did not end. Both
faults have a named test now, and the last run began from nothing after both repairs, with histories that no run had
before.

A run that finds nothing says little about faults that its steps cannot reach, so each of 49 known faults was put back
alone: the newest one in commit 3489533, five in 944abce, and the others in ffcf6c2. 1,000 histories ran on each: 100 in
each of the seven arrangements, 100 after two takeovers and 200 about lists. They found 21 of the 49. The other 28 only
a named test finds. One run was made for each fault, and the numbers of good histories differ a little from run to run,
because the program does several things at once.

| Fault, put back | Found in how many of the nine runs | Good histories before that, in the quickest run | Named tests that find it |
|---|---|---|---|
| A computer between two others shows only its own list of members, not the rival one | 9 | 1 | 4 |
| A computer that is added again stays in the list as what it was before, too | 9 | 1 | 13 |
| A folder from an old backup brings an old key back | 8 | 0 | 21 |
| Deletes what a newer version of Vixi Memory wrote | 8 | 2 | 2 |
| Clears the old folder of a computer that came back under a new name before all of it was read | 7 | 1 | 1 |
| Says that a computer was removed, when somebody had taken over | 7 | 2 | 7 |
| The time of a goodbye comes from the clock alone | 7 | 3 | 1 |
| Leaves a place without a last look there | 7 | 5 | 12 |
| A goodbye before going to another memory is tried only once | 7 | 5 | 2 |
| Says that nothing was shared, though the new computer is in the list | 7 | 16 | 2 |
| Leaves its memory before the new one is there | 5 | 2 | 3 |
| An owner cannot start anew in its own place | 5 | 6 | 4 |
| After a restart, only the names of rival lists are left, not what is in them | 4 | 42 | 4 |
| What was sealed with a key that the new list lacks is not sealed again | 3 | 0 | 2 |
| A takeover leaves out the key of a rival takeover | 3 | 1 | 2 |
| Goes on writing while the person is asked about a new owner | 3 | 17 | 7 |
| Deletes while a full cloud drive has not taken the new files | 2 | 0 | 2 |
| The question about a new owner stays after sharing has stopped | 1 | 12 | 3 |
| Puts its list back without end where somebody keeps deleting it | 1 | 37 | 1 |
| A takeover that fails leaves things changed | 1 | 60 | 4 |
| A folder from before the person's answer counts as the one of now | 1 | 108 | 1 |

Only a named test finds these:

- Does not look a last time whether the other side stopped the pairing
- Leaves without a goodbye while there are two lists
- Goes to another memory without a goodbye after there were two lists
- Uses old file names again after a backup
- New recovery words are not noticed if their list has a lower number
- Nobody says what removed computers were called
- One old file that the cloud refused holds up all deletions
- A pairing that fails late does not say what to do
- A computer that was added says that it failed
- Says nothing of files that wait for the cloud
- Asks the system in every round about files that have arrived
- An owner is asked about its own takeover
- A folder from an old backup brings an old report back
- Does not say that two computers have no place in common
- Does not warn about a computer that was never heard of
- Says that a computer that moved has no place in common with this one
- Goes to another memory without a last look at the places of the old one
- Forgets what it could not read when the owner changes
- Does not see that two names mean one place
- An older word of a computer takes the place of its last one
- The first key does not stay the first
- Only the owner deletes the messages of a pairing
- The next list has a lower number than one that it ends
- A list of somebody who went apart leaves this computer out
- A takeover sees a rival one only if this computer had looked before
- Nobody clears the old folder of a computer that came back under a new name
- Deletes the goodbye in the folder of a computer that another list had removed
- A computer from a backup does not know its own goodbye if it cannot open it

Three of these were first seen in other random runs: the one about the messages of a pairing, and the last two. The
1,000 here found none of them again.

## Between two real computers

A MacBook Air and a MacBook Pro in one home, each with a memory of its own that held only notes of this test. From the
moment something was saved or done on one of them until the other had it:

| | GitHub, private repository | Tailscale |
|---|---|---|
| A new note, 14 over GitHub and 12 over Tailscale | 13 to 54 s, median 26 s | 0.6 to 21 s, median 19 s |
| An erased message is gone | 23 s | not measured |
| Adding the way on the first computer | 7 s | 0.04 s |
| The other one uses the new way too | | 77 s |

Joining: the code was there after 2.3 s, the three numbers after 12 s, and it was done 29 s after both had said that they
are the same. After that, the notes from before took 54 s to reach the new computer, and 109 s to come from it.

What was tried after that, in this order, and went as it should: one way dropped, the other one alone, the first one back
again; more than three minutes in which nobody did anything; the owner removes the other computer, which gets no new note
and keeps what it had; a third memory brings everything back with the 24 words, 22 s after they were typed in; and the
first computer asks its user whether that was them, 43 s later. After their yes, the first new note took 73 s.

What is saved goes out at once. The waiting is on the other side: while a computer is used, it looks once a minute at a git
host and every 20 seconds at another computer or a folder. Only one run was made, on a home network.

## How to read this

- **No cloud drive was measured.** The iCloud Drive of this Mac was full. It said so within two seconds for each of three
  made-up files, which is what the warning in the window is made from. That a file has arrived was not seen on a real one.
  How long Apple takes to carry a file to another Mac is not measured, and neither is a file that iCloud has removed from
  the disk to save space.
- Both computers were processes on one Mac with 18 cores. macOS was looking through photos and text meanwhile, which took
  about one of them. The S3 server, Versity's gateway in a container, was on it too, so there is no network in that column.
- Joining waits for the other side by looking every 2 s. That is most of the time for a folder. The person's own time to
  compare the numbers is not in it: the script says "the same" at once.
- Bytes are the sizes of the sealed files. Git adds a little, and GitHub keeps what was deleted for a while.
- The words are made up, with a natural spread. They compress differently from what people write.
- Tailscale needs two computers and is only in the second table.

## What it found

GitHub makes the first branch that an empty repository gets the main one, and then refuses to delete it. That was the
branch of our test file, so nobody could have started on an empty repository. No test had noticed, because a plain git
repository does not do this. Now an empty repository first gets a branch `main` that says what it is. The run above
used the same repository after that branch had been added by hand, so the first push to an empty one is covered by a
test that imitates GitHub, not by GitHub itself.
