"""A small model of docs/SHARING.md: computers, each with a database and a folder, and ways between them that lag, lose
and reorder. `python3 bench/sharing/model.py [runs] [first seed]` does the named cases, then as many random histories.

After every step: what was in a computer's folder on a way is still in it, or, if nobody writes to that one any more, in
another. At the end: all have the same, nothing that was erased is anywhere, and nobody writes any more. Without any one
of the RULES a named case has to fail, so each of them is needed. MODEL.md says what this shows and what not."""

import copy
import random
import sys
from typing import NamedTuple

HOUR, DAY = 60, 24 * 60
# A version of a record: four times its number, and one bit for each of the two places where something can be cut out.
ERASED = 4 * 10**6
TEXTS = range(4)
KEYS = range(12)
# Records in a full file, and how many files that are at most half full may lie side by side.
FULL, MANY = 4, 3
SPOILED = "spoiled"

RULES = {
    "names": "no name is used twice",
    "joins": "a computer that comes back to a way begins another folder",
    "goodbye": "the report that says goodbye is never deleted",
    "last": "a goodbye is the last word in its folder, whatever the clock said",
    "loose": "nothing is deleted while a record is in no file of ours",
    "moment": "what may go is decided at one moment, after the list",
    "whole": "nothing is deleted before all of our files are there",
    "known": "nothing is deleted that was not read",
    "own": "what lies in our own folder is read too",
    "hour": "in a cloud folder our files have to be there for an hour first",
    "picture": "in a cloud folder that hour is for what was ours when it began",
    "uptime": "the hour is measured with a clock that nobody can set",
    "erased": "every file of ours with a text that was erased or cut goes at once",
    "full": "files that are more than half full are not combined",
    "local": "a file in our folder that the database does not know is read before it goes",
    "backup": "after a backup came back, all files of ours get new names",
    "copy": "a computer stops when somebody else writes in its name",
    "again": "what could not be read is tried again, at once if it changed and else after an hour",
}


class Broken(Exception):
    pass


def join(one, other):
    """The later version. Of the same one, everything is cut that is cut in either."""
    return one | other if one >> 2 == other >> 2 else max(one, other)


def has(rows, key, version):
    there = rows.get(key)
    return there is not None and join(there, version) == there


def rows_of(contents):
    rows = {}
    for content in contents:
        if isinstance(content, tuple) and not isinstance(content, (Report, Roster)):
            for key, version in content:
                rows[key] = join(rows.get(key, 0), version)
    return rows


class Report(NamedTuple):
    at: int
    gone: bool


class Roster(NamedTuple):
    epoch: int
    members: frozenset
    former: frozenset


class Way:
    """A path is (folder, name), a folder (computer, join), a name (hash or kind, number)."""

    def __init__(self, world, name, cloud):
        self.world, self.name, self.cloud = world, name, cloud
        self.files, self.past, self.copies, self.moving = {}, [{}], {}, []
        self.is_down, self.stuck = False, set()
        # What somebody took away by hand and its computer will put back, and what the person did not want any more.
        self.lost, self.unwanted = {}, set()

    def view(self, who):
        return self.copies.setdefault(who, dict(self.files)) if self.cloud else self.files

    def list(self, who):
        if self.is_down:
            return None
        if not self.cloud and self.world.chance(0.1):
            return dict(self.world.dice.choice(self.past))
        return dict(self.view(who))

    def change(self, who, path, content):
        """Writes a file, or deletes it if there is no content."""
        self.world.writes += 1
        put(self.view(who), path, content)
        if not self.cloud:
            self.lost.pop(path, None)
        if self.cloud:
            self.moving.append((self.world.time, who, None, path, content))
        else:
            self.past = self.past[-5:] + [dict(self.files)]

    def deliver(self, which):
        """One change goes on from a computer to the cloud, or from there to a computer. Those of one file keep their
        order."""
        _, source, goal, path, _ = self.moving[which]
        which = next(n for n, one in enumerate(self.moving) if one[1:4] == (source, goal, path))
        time, _, _, _, content = self.moving.pop(which)
        if goal is not None:
            return put(self.copies[goal], path, content)
        put(self.files, path, content)
        self.lost.pop(path, None)
        self.moving += [(time, None, other, path, content) for other in self.copies if other != source]

    def deliver_old(self, age):
        while old := [n for n, one in enumerate(self.moving) if one[0] <= self.world.time - age]:
            self.deliver(old[0])

    def by_hand(self, path, content):
        """Somebody else changes a file, everywhere at once. Not a goodbye, or nobody knows that its computer left."""
        self.deliver_old(0)
        old = self.files.get(path)
        if old is None or old == SPOILED or isinstance(old, Report) and old.gone:
            return
        self.lost[path] = old
        for files in [self.files, *self.copies.values()]:
            put(files, path, content)

    def rows(self):
        """What is in each folder."""
        folders = {}
        for path, content in [*self.files.items(), *self.lost.items()]:
            if path not in self.unwanted:
                folders.setdefault(path[0], []).append(content)
        return {folder: rows_of(contents) for folder, contents in folders.items()}


def put(files, path, content):
    if content is None:
        files.pop(path, None)
    else:
        files[path] = content


class Seen:
    """What a computer remembers of a way until it is started again."""

    def __init__(self):
        # What the last list showed, and the newest report in each folder.
        self.there, self.reports = {}, {}
        # Since when each of our files is listed, and what may be deleted when an hour is over.
        self.since, self.waiting = {}, None
        # The rosters and reports that we looked at, as they were listed, and when that was if one was damaged.
        self.looked, self.bad = {}, {}


class Computer:
    def __init__(self, world, name, roster):
        self.world, self.name, self.id = world, name, name
        self.skew, self.stopped, self.disk_is_full = 0, None, False
        # Ways where it has a folder that the backup it comes from does not know.
        self.forgotten = set()
        # The database: the records, the files of our folder, the hashes that were read.
        self.db, self.held, self.read = {}, {}, set()
        # Our folder, and state.json: the number of our folder on each way, where we left and nobody was told yet, the
        # roster, and what we last said.
        self.folder, self.joins, self.goodbyes = {}, {}, []
        self.roster, self.roster_name = roster, ("roster", world.number())
        self.said, self.said_at = None, -1
        self.start()

    def start(self):
        """After a crash, a restore, or in the morning."""
        self.seen, self.rosters, self.round, self.reports_anew = {}, [], None, False
        self.began, self.up = self.clock(), self.world.time

    def clock(self):
        return self.world.time + self.skew

    def uptime(self):
        return self.world.time - self.up if self.world.has("uptime") else self.clock()

    def use(self, way):
        self.joins[way] = self.world.number() if self.world.has("joins") else 0
        self.seen.pop(way, None)

    # ---- the database and our folder ----

    def goes(self, name):
        """Whether a file of ours has a text that was erased, or something that was cut out."""
        if not self.world.has("erased"):
            return False
        there = [(key, version, self.db.get(key, version)) for key, version in self.held[name]]
        return any(key in TEXTS and here != version and (here == ERASED or here >> 2 == version >> 2)
                   for key, version, here in there)

    def ours(self):
        return {name for name in self.held if not self.goes(name)}

    def loose(self):
        there = {row for name in self.ours() for row in self.held[name]}
        return {key for key, version in self.db.items() if (key, version) not in there}

    def learn(self, rows):
        self.read.add(hash_of(rows))
        lacks = []
        for key, version in rows:
            self.db[key] = join(self.db.get(key, 0), version)
        loose = self.loose()
        for key, version in rows:
            if key in loose and self.db[key] == version:
                lacks.append((key, version))
        yield from self.write(lacks)

    def write(self, rows):
        for start in range(0, len(rows), FULL):
            part = tuple(sorted(rows[start:start + FULL]))
            if self.disk_is_full:
                return
            name = (hash_of(part), self.world.number() if self.world.has("names") else 0)
            self.folder[name] = part
            self.world.writes += 1
            yield
            self.held[name] = part
            self.read.add(name[0])

    def pack(self):
        for name in [name for name in self.held if name not in self.folder]:
            del self.held[name]
        for name in [name for name in self.folder if name not in self.held]:
            if name[0] not in self.read and self.world.has("local"):
                yield from self.learn(self.folder[name])
        going = {name for name in self.held if self.goes(name)}
        for name in self.ours():
            old = sum(self.db[key] != version for key, version in self.held[name])
            if old * 2 > len(self.held[name]):
                going.add(name)
        most = FULL // 2 if self.world.has("full") else FULL
        small = {name for name in self.held if len(self.held[name]) <= most} - going
        if len(small) > MANY:
            going |= small
        there = {row for name in self.held if name not in going for row in self.held[name]}
        yield from self.write([row for row in sorted(self.db.items()) if row not in there])
        if not self.loose_but(going):
            for name in going:
                self.held.pop(name, None)
        for name in [name for name in self.folder if name not in self.held]:
            del self.folder[name]

    def loose_but(self, going):
        """What is in no file but these."""
        there = {row for name in self.held if name not in going for row in self.held[name]}
        return {key for key, version in self.db.items() if (key, version) not in there}

    def report(self):
        if self.said is None or self.reports_anew or self.clock() - self.said_at >= DAY:
            self.said = self.new_report(False)
            self.reports_anew = False
            self.world.writes += 1

    def new_report(self, gone):
        """Time only goes on in these, whatever the clock says."""
        self.said_at = max(self.clock(), self.said_at + 1)
        name = ("report", self.world.number())
        self.read.add(name)
        return name, Report(self.said_at, gone)

    def files(self):
        """What the others should see of our folder."""
        files = {name: self.folder[name] for name in self.ours() if name in self.folder}
        return files | dict([(self.roster_name, self.roster), self.said])

    # ---- a round ----

    def rounds(self):
        """Everybody else can do something wherever this yields, and the computer can stop there."""
        for _ in range(3):
            is_new = yield from self.once()
            if not is_new or self.stopped:
                return

    def once(self):
        """Once over all ways. True if something was new."""
        self.say_goodbye()
        yield from self.pack()
        self.report()
        answered = []
        for way in [self.world.ways[name] for name in sorted(self.joins)]:
            if self.list(way):
                answered.append(way)
                self.rosters += [content for _, content in self.unseen(way, "roster")]
            yield
        newest = max([self.roster, *self.rosters], key=lambda roster: roster.epoch)
        if newest != self.roster:
            self.follow(newest)
            return True
        is_new = False
        for way in answered:
            if self.stopped or way.name not in self.joins:
                return is_new
            is_new |= yield from self.visit(way)
        return is_new

    def list(self, way):
        there, seen = way.list(self.name), self.seen.setdefault(way.name, Seen())
        if there is None:
            return False
        folders = {folder for folder, _ in there}
        seen.there = there
        seen.reports = {folder: report for folder, report in seen.reports.items() if folder in folders}
        if self.world.has("again"):
            seen.looked = {path: listed for path, listed in seen.looked.items() if there.get(path) == listed}
        return True

    def unseen(self, way, kind):
        """The rosters, or the reports of members, that we did not look at yet."""
        seen, found = self.seen[way.name], []
        for path in sorted(seen.there, key=str):
            (computer, _), name = path
            is_wanted = name[0] == kind and (kind == "roster" or computer in self.roster.members)
            is_late = self.world.has("again") and self.uptime() - seen.bad.get(path, self.uptime()) >= HOUR
            if is_wanted and (path not in seen.looked or is_late):
                content = way.view(self.name).get(path)
                seen.looked[path] = seen.there[path]
                seen.bad.pop(path, None)
                if content is None or content == SPOILED:
                    seen.bad[path] = self.uptime()
                else:
                    found.append((path, content))
        return found

    def follow(self, roster):
        if self.id not in roster.members:
            self.stopped = "removed"
            return
        self.roster, self.roster_name = roster, ("roster", self.world.number())
        for seen in self.seen.values():
            seen.looked, seen.bad = {}, {}

    def visit(self, way):
        seen, is_new = self.seen[way.name], False
        if self.hear(way, seen):
            return True
        for path in sorted(seen.there, key=str):
            (computer, _), name = path
            is_wanted = computer in self.roster.members and (computer != self.id or self.world.has("own"))
            if name[0] in ("roster", "report") or not is_wanted or name[0] in self.read:
                continue
            content = way.view(self.name).get(path)
            if content is None or content == SPOILED or path in way.stuck or self.world.chance(0.1):
                continue
            yield from self.learn(content)
            is_new = True
            if computer == self.id and self.world.has("backup"):
                self.reports_anew = True
                for old in list(self.held):
                    self.read.add(old[0])
                    del self.held[old]
            yield
        mine = (self.id, self.joins[way.name])
        for name, content in sorted(self.files().items(), key=str):
            if self.is_there(seen, mine, name, content):
                continue
            self.reports_anew |= name in seen.since
            seen.since[name] = None
            way.change(self.name, (mine, name), content)
            yield
        yield from self.delete(way, seen, mine)
        return is_new

    def hear(self, way, seen):
        """What the computers say about themselves. True if there is something in our name that we did not write."""
        mine = (self.id, self.joins[way.name])
        was_here, begins_again = mine in seen.reports, False
        for (folder, name), report in self.unseen(way, "report"):
            if folder[0] == self.id and name not in self.read:
                if was_here and report.at > self.began and self.world.has("copy"):
                    self.stopped = "copied"
                    return True
                self.read.add(name)
                self.said_at = max(self.said_at, report.at)
                self.reports_anew = begins_again = True
            if folder == mine and report.gone and self.world.has("joins"):
                self.use(way.name)
                return True
            both = report, seen.reports.get(folder, report)
            seen.reports[folder] = max(both, key=lambda one: (one.gone and self.world.has("last"), one.at))
        return begins_again

    def is_there(self, seen, mine, name, content):
        is_right = seen.there.get((mine, name)) == content
        if is_right and seen.since.get(name) is None:
            seen.since[name] = self.uptime()
        elif not is_right and name in seen.since:
            seen.since[name] = None
        return is_right

    def is_over(self, seen, mine, path, files):
        folder, name = path
        if folder == mine:
            return name not in files
        if folder[0] in self.roster.members:
            is_gone = folder in seen.reports and seen.reports[folder].gone
            return (is_gone or folder[0] == self.id) and (name[0] != "report" or not self.world.has("goodbye"))
        return folder[0] in self.roster.former

    def picture(self, seen, mine):
        """What is ours, and what nobody needs any more."""
        if self.loose() and self.world.has("loose"):
            return None
        files = self.files()

        def is_known(path):
            (computer, _), name = path
            if name[0] in ("roster", "report"):
                return path in seen.looked or name[0] == "report" and computer not in self.roster.members
            is_former = computer in self.roster.former and not self.lacks(seen.there[path])
            return name[0] in self.read or is_former or not self.world.has("known")

        old = [path for path in seen.there if self.is_over(seen, mine, path, files) and is_known(path)]
        return (files, old) if old else None

    def delete(self, way, seen, mine):
        picture, seen.waiting = seen.waiting, None
        if picture is None:
            picture = self.picture(seen, mine)
            if picture is None or not self.list(way):
                return
            yield
            if self.world.has("moment"):
                picture = self.picture(seen, mine)
            else:
                files = self.files()
                picture = files, [path for path in seen.there if path[0] == mine and path[1] not in files]
            if picture is None:
                return
        files, old = picture
        is_whole = all([self.is_there(seen, mine, name, content) for name, content in files.items()])
        if not is_whole and self.world.has("whole"):
            return
        if way.cloud and self.world.has("hour"):
            if not self.world.has("picture"):
                files = self.files()
                old = [path for path in seen.there if self.is_over(seen, mine, path, files)]
            since = [seen.since.get(name) for name in files]
            if any(time is None or self.uptime() - time < HOUR for time in since):
                seen.waiting = picture if self.world.has("picture") else None
                return
        yield
        for path in sorted(old, key=str):
            if path in way.view(self.name):
                way.change(self.name, path, None)

    def lacks(self, content):
        """Whether a file has something that is not here, or cannot be read."""
        return content == SPOILED or not all(has(self.db, key, version) for key, version in content)

    # ---- the person ----

    def answer(self, way, is_wanted):
        """What to do with that which a removed computer left and nobody has."""
        self.round = None
        for (folder, name), content in list(way.view(self.name).items()):
            if folder[0] in self.roster.former and isinstance(name[0], str) and name[0].startswith("h"):
                if self.lacks(content):
                    if is_wanted and content != SPOILED:
                        list(self.learn(content))
                    else:
                        way.unwanted.add((folder, name))
                        way.change(self.name, (folder, name), None)

    def edit(self, key):
        if self.db.get(key) != ERASED:
            self.db[key] = ((self.db.get(key, 0) >> 2) + 1) << 2

    def cut(self, key, place):
        if self.db.get(key, ERASED) != ERASED:
            self.db[key] |= 1 << place

    def erase(self, key):
        if key in self.db:
            self.db[key] = ERASED

    def leave(self, way):
        """Deletes nothing there."""
        self.round = None
        self.goodbyes.append((way.name, (self.id, self.joins.pop(way.name))))
        self.seen.pop(way.name, None)
        self.say_goodbye()

    def say_goodbye(self):
        """Where a way does not answer, the next round tries again."""
        for way, folder in self.goodbyes:
            if not self.world.ways[way].is_down:
                name, report = self.new_report(True)
                self.world.ways[way].change(self.name, (folder, name), report)
        self.goodbyes = [goodbye for goodbye in self.goodbyes if self.world.ways[goodbye[0]].is_down]

    def back_up(self):
        state = self.joins, self.goodbyes, self.roster, self.roster_name, self.said, self.said_at, self.id
        return copy.deepcopy(((self.db, self.held, self.read), (self.folder, *state)))

    def restore(self, backup, folder, database):
        old, used = copy.deepcopy(backup), self.joins
        if database:
            self.db, self.held, self.read = old[0]
        if folder:
            (self.folder, self.joins, self.goodbyes, *state) = old[1]
            (self.roster, self.roster_name, self.said, self.said_at, self.id) = state
            self.forgotten |= {way for way, join in used.items() if self.joins.get(way) != join}
        self.start()


def hash_of(rows):
    return "h" + str(sorted(rows))


class World:
    def __init__(self, without=None, seed=None, clouds=()):
        self.without, self.dice, self.has_faults = without, random.Random(seed), seed is not None
        self.time, self.writes, self.numbers = 1000, 0, 0
        self.ways = {name: Way(self, name, name in clouds) for name in ("one", "two")}
        roster = Roster(1, frozenset("ABC"), frozenset())
        self.computers = [Computer(self, name, roster) for name in "ABC"]
        self.before = {}

    def has(self, rule):
        return rule != self.without

    def chance(self, much):
        return self.has_faults and self.dice.random() < much

    def number(self):
        self.numbers += 1
        return self.numbers

    # ---- what happens ----

    def step(self, computer):
        """A little of a round. False when it is over."""
        if computer.stopped:
            return False
        computer.round = computer.round or computer.rounds()
        try:
            next(computer.round)
        except StopIteration:
            computer.round = None
        self.look()
        return computer.round is not None

    def sync(self, *computers):
        for computer in computers:
            while self.step(computer):
                pass

    def wait(self, minutes):
        self.time += minutes
        for way in self.ways.values():
            while way.moving and min(one[0] for one in way.moving) <= self.time - 50:
                way.deliver(next(n for n, one in enumerate(way.moving) if one[0] <= self.time - 50))
                self.look()

    def remove(self, owner, other):
        owner.round = None
        roster = owner.roster
        members, former = roster.members - {other.id}, roster.former | {other.id}
        owner.roster, owner.roster_name = Roster(roster.epoch + 1, members, former), ("roster", self.number())

    def add(self, owner, new):
        """With new keys. All that it has is loose there."""
        owner.round = None
        new.id, new.stopped = f"{new.name}{self.number()}", None
        roster = owner.roster
        owner.roster = Roster(roster.epoch + 1, roster.members | {new.id}, roster.former)
        owner.roster_name = ("roster", self.number())
        new.held, new.folder, new.roster, new.roster_name = {}, {}, owner.roster, ("roster", self.number())
        new.said = None
        new.start()
        for way in new.joins:
            new.use(way)

    # ---- what has to be true ----

    def in_use(self, way):
        """The folders that somebody writes to. After a backup, one can use a folder again where it had said goodbye."""
        gone = {folder for (folder, _), content in way.files.items() if isinstance(content, Report) and content.gone}
        return {(one.id, one.joins[way.name]) for one in self.computers
                if way.name in one.joins and one.stopped != "removed"} - gone

    def look(self):
        members = max((one.roster for one in self.computers), key=lambda roster: roster.epoch).members
        now = {way.name: way.rows() for way in self.ways.values()}
        for name, folders in self.before.items():
            in_use = self.in_use(self.ways[name])
            for folder, rows in folders.items():
                there = dict(now[name].get(folder, {}))
                if folder not in in_use or folder[0] not in members:
                    # Also where the person is asked about it, because that one was removed.
                    for key, version in [row for others in now[name].values() for row in others.items()]:
                        there[key] = join(there.get(key, 0), version)
                for key, version in rows.items():
                    if not has(there, key, version):
                        raise Broken(f"record {key} left the folder {folder} on way {name}")
        self.before = now

    def answer(self, computer, way, is_wanted):
        computer.answer(way, is_wanted)
        self.before = {way.name: way.rows() for way in self.ways.values()}

    def has_twin(self, computer):
        return any(other.id == computer.id for other in self.computers if other is not computer)

    def rest(self):
        """Everything works, and everybody goes on until nobody writes any more."""
        self.has_faults = False
        for way in self.ways.values():
            way.is_down, way.stuck = False, set()
        for computer in self.computers:
            computer.disk_is_full = False
        quiet = 0
        for _ in range(40):
            before = self.writes
            for computer in self.computers:
                self.sync(computer)
            self.wait(HOUR + 1)
            quiet = quiet + 1 if self.writes == before else 0
            if quiet == 4:
                return
        raise Broken("they never stop writing")

    def end(self):
        # The first one goes to every way, so that nobody is alone. The others go once more to where they have a folder
        # that their backup did not know. Nobody else can tell that they are gone from there.
        for one in self.computers:
            for way in sorted(self.ways if one is self.computers[0] else one.forgotten):
                if way not in one.joins:
                    one.use(way)
        self.rest()
        # What the window asks for: whoever was removed or copied comes again as somebody else.
        for computer in [computer for computer in self.computers if computer.stopped]:
            owner = next(one for one in self.computers if not one.stopped)
            if computer.stopped == "copied" and self.has_twin(computer):
                continue
            if computer.id in owner.roster.members:
                self.remove(owner, computer)
            self.add(owner, computer)
        self.rest()
        for way in self.ways.values():
            self.answer(self.computers[0], way, True)
        self.rest()
        going = [computer for computer in self.computers if not computer.stopped]
        for computer in going:
            if computer.stopped is None and computer.db != going[0].db:
                raise Broken(f"{computer.name} has something else than {going[0].name}")
        texts = {key: version for key, version in going[0].db.items() if key in TEXTS}
        for way in self.ways.values():
            for (folder, name), content in way.files.items():
                for key, version in rows_of([content]).items():
                    is_cut = key in texts and texts[key] >> 2 == version >> 2 and texts[key] != version
                    if texts.get(key) == ERASED != version or is_cut:
                        raise Broken(f"erased text {key} is still in {folder} on way {way.name}")


# ---- random histories ----


def history(seed, without=None, steps=150):
    world = World(without, seed, clouds=[(), ("one",), ("one", "two")][seed % 3])
    dice, backups = world.dice, {}
    shape = dice.choice([["one", "one", "one"], ["both", "one", "two"], ["both"] * 3])
    for computer, ways in zip(world.computers, shape):
        for way in ["one", "two"] if ways == "both" else [ways]:
            computer.use(way)
    acts = {
        "step": 60, "sync": 6, "edit": 14, "cut": 3, "erase": 4, "stop": 4, "clock": 2, "wait": 8, "deliver": 10,
        "back up": 2, "restore": 2, "leave": 2, "come": 3, "down": 2, "full": 2, "lose": 1, "spoil": 1, "remove": 1,
        "add": 2, "answer": 1,
    }
    for _ in range(steps):
        act = dice.choices(list(acts), list(acts.values()))[0]
        computer, way = dice.choice(world.computers), world.ways[dice.choice(["one", "two"])]
        if act == "step":
            world.step(computer)
        elif act == "sync":
            world.sync(computer)
        elif act == "edit":
            computer.edit(dice.choice(KEYS))
        elif act == "cut":
            computer.cut(dice.choice(TEXTS), dice.randrange(2))
        elif act == "erase":
            computer.erase(dice.choice(TEXTS))
        elif act == "stop":
            computer.start()
        elif act == "clock":
            computer.skew += dice.choice([-3, -1, 1, 3]) * HOUR
        elif act == "wait":
            world.wait(dice.choice([1, 5, 20, 61, DAY]))
        elif act == "deliver" and way.moving:
            way.deliver(dice.randrange(len(way.moving)))
            world.look()
        elif act == "back up":
            backups[computer.name] = computer.back_up(), computer.id, computer.roster
        elif act == "restore" and computer.name in backups and not computer.stopped:
            backup, was, roster = backups.pop(computer.name)
            # An owner that does not know its last list would make another beside it. The program says so and stops.
            if was == computer.id and (computer.name != "A" or roster == computer.roster):
                computer.restore(backup, *dice.choice([(True, True), (True, False), (False, True)]))
        elif act == "leave" and way.name in computer.joins and len(computer.joins) > 1 and not computer.stopped:
            computer.leave(way)
        elif act == "come" and way.name not in computer.joins:
            computer.round = None
            computer.use(way.name)
        elif act == "down":
            way.is_down = not way.is_down
        elif act == "full":
            computer.disk_is_full = not computer.disk_is_full
        elif act in ("lose", "spoil") and way.files:
            path = dice.choice(sorted(way.files, key=str))
            way.by_hand(path, None if act == "lose" else SPOILED)
            world.look()
        elif act == "remove" and computer.name != "A" and computer.id in world.computers[0].roster.members:
            world.sync(world.computers[0])
            world.remove(world.computers[0], computer)
        elif act == "add" and computer.stopped == "removed":
            world.add(world.computers[0], computer)
        elif act == "answer" and not computer.stopped and way.name in computer.joins:
            world.answer(computer, way, dice.random() < 0.5)
    world.end()


# ---- named cases ----


def meet(without, clouds=(), way="one"):
    """Three computers on one way, with something that all of them have."""
    world = World(without, clouds=clouds)
    for computer in world.computers:
        computer.use(way)
    world.computers[0].edit(9)
    for _ in range(3):
        world.sync(*world.computers)
        world.wait(HOUR + 1)
    return world, world.ways[way], *world.computers


def an_old_list_shows_a_file_that_was_deleted(without):
    """What is left of a file is the same as a file that was there before."""
    world, way, a, b, _ = meet(without)
    a.edit(5)
    world.sync(a)
    a.edit(0), a.edit(1)
    # As if it was combined with the others.
    a.held = {name: rows for name, rows in a.held.items() if (5, 4) not in rows}
    old = dict(way.files)
    world.sync(a, b)
    b.edit(0), b.edit(1)
    world.sync(b)
    way.list = lambda _: old | way.files
    world.sync(a)
    del way.list
    world.end()


def a_backup_brings_back_a_file_that_was_deleted(without):
    """The same with a backup, so also if each file has a name of its own."""
    world, way, a, _, _ = meet(without)
    a.edit(5)
    world.sync(a)
    backup, old = a.back_up(), dict(way.files)
    a.edit(0), a.edit(1)
    # As if it was combined with the others.
    a.held = {name: rows for name, rows in a.held.items() if (5, 4) not in rows}
    world.sync(a)
    a.restore(backup, True, True)
    way.list = lambda _: old | way.files
    world.sync(a)
    del way.list
    world.end()


def somebody_clears_a_folder_while_its_computer_comes_back(without):
    """It said goodbye, another one looked and is about to delete, and now it writes there again."""
    for steps in range(1, 30):
        world, way, a, b, _ = meet(without)
        a.use("two"), b.use("two")
        b.edit(5)
        world.sync(b, a)
        b.leave(way)
        for _ in range(steps):
            world.step(a)
        b.use("one")
        world.sync(b)
        world.step(a)
        if not has(way.rows().get(("B", b.joins["one"]), {}), 5, 4):
            raise Broken("what it wrote there is gone")
        world.end()


def files_come_after_the_goodbye(without):
    """A cloud brings the last file of a computer that is gone after its goodbye."""
    world, way, a, b, c = meet(without, clouds=("one",))
    b.use("two"), a.use("two")
    b.edit(0)
    world.sync(b)
    b.leave(way)
    late = [one for one in way.moving if one[3][1][0].startswith("h")]
    way.moving = [one for one in way.moving if one not in late]
    way.deliver_old(0)
    for _ in range(4):
        world.sync(a, c)
        world.time += HOUR + 1
        way.deliver_old(0)
    way.moving += [(world.time, *one[1:]) for one in late]
    way.deliver_old(0)
    a.erase(0)
    world.end()


def a_goodbye_is_older_than_a_report(without):
    """By its own clock. The clock was wrong, and its folder came from a backup before it left."""
    world, way, a, b, _ = meet(without)
    a.use("two"), b.use("two")
    b.edit(0)
    world.sync(b, a)
    backup = b.back_up()
    b.skew = 3 * DAY
    world.sync(b)
    b.restore(backup, True, False)
    b.skew = 0
    b.leave(way)
    a.erase(0)
    world.end()


def the_disk_is_full(without):
    """The old file has to go, and there is no room for the one that takes its place."""
    world, _, a, _, _ = meet(without)
    a.edit(0), a.edit(5)
    world.sync(a)
    a.erase(0)
    a.disk_is_full = True
    world.sync(a)
    world.end()


def something_is_erased_while_old_files_go(without):
    """The person erases something between the list and the deletion."""
    for steps in range(1, 30):
        world, _, a, _, _ = meet(without)
        a.edit(0), a.edit(5)
        world.sync(a)
        a.edit(9)
        for _ in range(steps):
            world.step(a)
        a.erase(0)
        world.sync(a)
        world.end()


def the_new_file_did_not_arrive(without):
    """A way takes the new file and loses it."""
    world, way, a, _, _ = meet(without)
    a.edit(9)
    real = way.change
    way.change = lambda who, path, content: real(who, path, content) if content is None else None
    world.sync(a)
    del way.change
    world.end()


def a_file_of_ours_cannot_be_read(without):
    """After a backup came back, our own folder on the way has something that only it has."""
    world, way, a, _, _ = meet(without)
    backup = a.back_up()
    a.edit(5)
    world.sync(a)
    a.restore(backup, True, True)
    way.stuck = {path for path, content in way.files.items() if (5, 4) in content}
    world.sync(a)
    world.end()


def only_our_folder_has_it(without):
    """The same, it can be read, and there is no other computer that could bring it back."""
    world, _, a, _, _ = meet(without)
    world.computers = [a]
    backup = a.back_up()
    a.edit(5)
    world.sync(a)
    a.restore(backup, True, True)
    world.end()
    if a.db.get(5) != 4:
        raise Broken("it did not come back")


def a_deletion_overtakes_the_new_file(without):
    """In a cloud folder any change can be the first one to leave this computer."""
    world, way, a, _, _ = meet(without, clouds=("one",))
    a.edit(9)
    for _ in range(3):
        world.sync(a)
    for one in [one for one in way.moving if one[4] is None]:
        way.deliver(way.moving.index(one))
        world.look()
    world.end()


def somebody_works_all_day(without):
    """In a cloud folder something new comes every few minutes, and an erased text has to go all the same."""
    world, way, a, _, _ = meet(without, clouds=("one",))
    a.edit(0)
    world.sync(a)
    a.erase(0)
    for minute in range(0, 150, 5):
        a.edit(5 + minute // 5 % 6)
        world.sync(a)
        world.wait(5)
    if has(rows_of(way.files.values()), 0, 4) and not has(rows_of(way.files.values()), 0, ERASED):
        raise Broken("there is no erasure yet")
    if any((0, 4) in content for (folder, _), content in way.files.items() if folder[0] == "A"):
        raise Broken("an erased text is still there after two hours")
    world.end()


def the_clock_jumps(without):
    """The same as the one before the last, and somebody sets the clock."""
    world, way, a, _, _ = meet(without, clouds=("one",))
    a.edit(9)
    world.sync(a)
    a.skew += 3 * HOUR
    world.sync(a)
    for one in [one for one in way.moving if one[4] is None]:
        way.deliver(way.moving.index(one))
        world.look()
    world.end()


def a_file_holds_something_that_was_erased_here(without):
    """Most of the file is still as it was."""
    world, _, a, _, _ = meet(without)
    a.edit(0), a.edit(5), a.edit(6)
    world.sync(a)
    a.erase(0)
    world.end()


def files_that_cannot_be_fuller(without):
    """More of them than may lie side by side, and nothing is gained by writing them again."""
    world, _, a, _, _ = meet(without)
    for key in KEYS:
        for number in range(3):
            a.db[100 + 10 * key + number] = 4
        world.sync(a)
    world.end()


def the_folder_is_newer_than_the_database(without):
    """The database comes from a backup, and no way has what was said since."""
    world, way, a, _, _ = meet(without)
    backup = a.back_up()
    way.is_down = True
    a.edit(5)
    world.sync(a)
    a.restore(backup, False, True)
    world.sync(a)
    world.end()
    if a.db.get(5) != 4:
        raise Broken("it did not come back")


def the_disk_was_copied(without):
    """Two computers with one identity, and both are used."""
    world, way, a, _, _ = meet(without)
    twin = copy.copy(a)
    twin.restore(a.back_up(), True, True)
    twin.name = "A2"
    world.computers.append(twin)
    for number in range(4):
        a.edit(5), twin.edit(6)
        world.sync(a, twin)
        world.wait(HOUR)
    if (a.stopped, twin.stopped).count("copied") != 1:
        raise Broken("none of the two has stopped, or both have")
    world.end()


def a_list_of_computers_is_damaged(without):
    """Found by the random runs of the program. The others read the new list while it was damaged on the way."""
    world, way, a, b, c = meet(without)
    world.remove(a, b)
    world.sync(a)
    path = next(path for path, content in way.files.items() if isinstance(content, Roster) and content.epoch == 2)
    way.by_hand(path, SPOILED)
    world.sync(b, c)
    world.end()


CASES = {
    "names": an_old_list_shows_a_file_that_was_deleted,
    "backup": a_backup_brings_back_a_file_that_was_deleted,
    "joins": somebody_clears_a_folder_while_its_computer_comes_back,
    "goodbye": files_come_after_the_goodbye,
    "last": a_goodbye_is_older_than_a_report,
    "loose": the_disk_is_full,
    "moment": something_is_erased_while_old_files_go,
    "whole": the_new_file_did_not_arrive,
    "known": a_file_of_ours_cannot_be_read,
    "own": only_our_folder_has_it,
    "hour": a_deletion_overtakes_the_new_file,
    "picture": somebody_works_all_day,
    "uptime": the_clock_jumps,
    "erased": a_file_holds_something_that_was_erased_here,
    "full": files_that_cannot_be_fuller,
    "local": the_folder_is_newer_than_the_database,
    "copy": the_disk_was_copied,
    "again": a_list_of_computers_is_damaged,
}


def main(runs=300, first=0):
    is_right = True
    for rule, case in CASES.items():
        case(None)
        try:
            case(rule)
            print(f"NOT NEEDED  {case.__name__}: nothing breaks without the rule that {RULES[rule]}")
            is_right = False
        except Broken as why:
            print(f"ok  {case.__name__}: without the rule that {RULES[rule]}, {why}")
    for seed in range(first, first + runs):
        try:
            history(seed)
        except Broken as why:
            print(f"BROKEN  seed {seed}: {why}")
            is_right = False
    print(f"{runs} random histories from seed {first}")
    return is_right


if __name__ == "__main__":
    sys.exit(not main(*map(int, sys.argv[1:])))
