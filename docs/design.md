# Arena: version 1 design

Players get a production scenario, build a system for it, and submit it. We put that system through a simulation of real life, with growing load and server failures, and see how far it gets before it breaks.

Items marked **(draft)** are proposals that haven't been agreed yet. All numbers are starting guesses until we measure.

Diagrams: [Arena system design board](https://claude.ai/artifact/DbPXhR5SM4p9NJymPz9rTK). If the board and this page disagree, this page is right.

## How it works

```
Player ──> Web app ──> Postgres (players, challenges, entries, runs)
              ▲
              │ "next job?" / "still going" / "here's the result"
              │
            Judge (separate machine: runs one entry at a time)
```

1. An invited player signs in with GitHub, reads the story and starts from a template repo.
2. They build in GitHub Codespaces or their own editor, and practise with the same simulator the judge uses.
3. They submit an exact commit. Repos stay private until the challenge closes **(draft)**.
4. The judge builds the entry once, runs the simulation and reports back. Retries and final re-runs use the same build.
5. The result appears on the leaderboards.

## What "system" means

> A system is everything a player runs, on the servers we give them, to keep the scenario's promises to its users.

We fix the requests it must answer, the promises it must keep and the servers it runs on. The player decides everything inside: how many programs, which languages, which database, cache or queue, and how the parts work together. We never require a number of parts.

**What a player submits:** their code, the settings for any ready-made parts, and a Docker Compose file saying what runs on which server and which servers accept users' requests.

**Allowed:** general tools such as Postgres, Redis or nginx. **Not allowed:** a product that already solves the challenge. For The New Enemy, that means SpiceDB, OpenFGA and similar.

**Not part of it:** a website or app screens. The simulator plays the users.

## Three small servers (experiment)

Each entry gets three simulated servers. A simulated server is a group of containers that share 512 MB of memory **(draft)** and one CPU core that nothing else uses. When our test servers shared CPU time instead, swamping one of them made the others' slowest 1% five times slower.

All three run on the judge machine, next to the simulator. We expect that machine to need about 8 cores: three for the servers, four for the simulator and one for everything else.

We chose three over one because problems like The New Enemy come from copies of data that disagree, which can't happen on a single machine. It may not be permanent, so every run records:

| Measure | Question it answers |
|---|---|
| Time to build, start, run and clean up | How many runs fit in a day? |
| CPU and memory of each server | Are the limits right? |
| CPU and memory of the simulator | Is our own tool the bottleneck? |
| CPU used by everything else | What does faking three servers cost? |
| Disk and network use | What else would a cloud bill for? |

The cost of a run is the hours the machine is busy times its price per hour. Before moving to a cloud provider, we use these records to compare prices.

## The simulator

**The engine** is the same for every challenge. It sends the traffic, raises the load, kills servers, times every response and logs every answer.

**A scenario** is written for each challenge. It says what users do, how traffic grows, what goes wrong and what counts as breaking.

Every run has the same stages **(draft)**:

| Stage | What happens | Used for |
|---|---|---|
| 1. Shared load | Every entry faces the same gentle, fixed traffic, measured several times | Latency, reliability |
| 2. Kills | Under the same traffic, each server is killed and restarted, one at a time | Fault tolerance |
| 3. Climb | Load rises until the system breaks | Scale |

- Traffic arrives on schedule even when the system is slow, because real users don't wait for each other.
- If the simulator itself sends a request more than 50 ms late, or runs out of connections, the run is Closed and tried again. Otherwise we'd blame the system for our own problem.
- The climb is the exception. If the simulator reaches its own limit there, the score is the last load the system held, shown as "or more". Otherwise the fastest systems would be Closed three times and never get a score.
- The simulator runs one sender per CPU core and keeps at most 1,000 connections open to each server **(to build before the climb)**. Users still arrive on schedule. If every connection is busy they wait in line, and the wait counts as part of their time.
- Every server is killed once, so nobody wins or loses by luck. It comes back with its stored data.
- During the kills, slow answers and errors don't end the run, but the system has to be healthy again within 60 seconds.
- The shared load is at least 1,000 requests a second **(draft)**, because some systems only fail to recover when they're busy. The first version of our plain solution was healthy again in half a second at 200 requests a second, but never at 1,000.
- Users who get no answer within 1 second try another server, up to 3 times. This adds load exactly when a system is struggling.
- Answers are checked against the log after the run, so checking can't slow the simulator down. A wrong answer cuts the run off at the moment it happened.

## Leaderboards

| Board | Score |
|---|---|
| Scale | Highest load survived, marked "or more" if the simulator gave out first |
| Latency | p99 response time under the shared load: the middle of several short measurements. Failed requests count as slower than any answer |
| Reliability | Share of failed requests under the shared load |
| Fault tolerance | Slowest recovery of the three kills |

A single latency measurement can be far off. For the same test server, single measurements ranged from 1.3 to 11.2 ms, while the middle of three ranged from 1.4 to 2.7 ms.

Each board has an absolute ranking and a filter for each language. A player's best entry on each board counts **(draft)**. When a challenge closes, the top 5 on each board are run 3 more times and the middle score is final **(draft)**.

## First challenge: The New Enemy

> At 9:00:00, HR removes Bob from the Leadership folder.
> At 9:00:01, someone saves the layoffs list there.
> At 9:00:02, Bob hits refresh.

Based on the "new enemy" problem in section 2.2 of [Google's Zanzibar paper](https://storage.googleapis.com/gweb-research2023-media/pubtools/pdf/10683a8987dbf0c6d4edcafb9b4f05cc9de5974a.pdf) (2019).

**The system.** Groups contain people and other groups. Folders have viewers, who are people or groups. Files live in folders. The system accepts changes to these, and answers "can this person see this file?" The exact requests are in the [API contract](new-enemy-api.md).

**The pressure.** More checks per second, groups nested more deeply, constant access changes, and one file that goes viral.

**The traffic (draft).** One request in 20 is a change: a person or a team joins or leaves, or a file moves. The rest are checks, in four equal parts:

- someone whose access changed in the last second
- someone opening the viral file
- someone opening a file from a group they're in
- someone trying any file at all, usually one they can't see

Every entry gets exactly the same requests, each sent to any of its servers. Some people have two ways into a folder, so losing one of them must not lock them out.

**It breaks when:**

- **Leak:** someone is let in after the system confirmed their access was removed.
- **Lockout:** someone is refused after the system confirmed their access was granted.
- **Too slow:** p99 stays above 200 ms for 5 seconds during the climb.
- **Too many errors:** more than 1% of requests fail for 5 seconds during the climb.
- **No recovery:** the system is still unhealthy 60 seconds after a kill.

**How we spot a wrong answer.** An answer is right if it was true at any moment between sending the check and getting the answer. A change that overlaps with the check may or may not show. Once any try at a change has failed, we can't be sure of that link again, so the rest of the run accepts it either way.

## The queue

The runs table is the queue, and the judge takes the oldest waiting run. A run is always in one of these states:

| State | Means | What happens next |
|---|---|---|
| Waiting | In the queue | The judge takes it |
| Running | The judge says "still going" every 30 seconds | Scored, Failed or Closed |
| Scored | The simulation finished, however far the system got | Nothing |
| Failed | The player's system didn't build or start | No retry. The player sees the error and can submit again |
| Closed | The judge went silent for 2 minutes, or the simulator couldn't keep up before the climb | A new run starts with the same build. Late results are ignored |
| Flagged | Runs of this entry have been Closed 3 times | A person looks into it |

A system that breaks during the simulation is Scored, not Failed: breaking is how the game ends.

## Safety

- The judge never holds the database password or any other secret.
- Builds can use the internet. Runs can't.
- Runs have a time limit as well as CPU and memory limits.
- A player's Compose file is untrusted. We accept a short list of settings and refuse the rest, such as access to the judge's own files or network.

## Known limits

- The Scale board can't go higher than the simulator can. On a machine with 4 processors, it kept up with 40,000 requests a second while the system was healthy, and 10,000 while it was frozen. Against a very fast server, it gave out before the server did in 6 of 6 tries. With one sender per core and a connection limit, the server gave out first in 6 of 7.
- A server never faces more than 1,000 requests at once, so we won't catch a system that would break from too many open connections.
- We only catch a copy that runs behind if someone asks in time. At 1,000 requests a second, copies that were about 2 ms behind gave 7 wrong answers in 20 seconds, so a short run can miss a smaller delay.
- Practice machines are smaller than the judge, so a practice run finds mistakes but doesn't predict a score.
- The three servers share one machine's disk and operating system, so one can slow another, and the network between them is unrealistically fast. We add a small delay between them.
- Killing the containers doesn't cut the power, so data that was written but not yet forced to disk survives the crash. Catching that needs a harsher test.
- One judge means a queue at the deadline: about 2.5 hours if 15 players submit at once and each run takes 10 minutes.

## Biggest risk

**Tested: a plain database is not enough to win.** A single database with no caching never gives a stale answer. If it were also fast enough, there'd be no tradeoff and the challenge would be dull. So we built [one](../solutions/plain) and measured it on a machine with 4 processors:

| | Our plain solution |
|---|---|
| Leaks and lockouts | None |
| Breaks at | 8,000 to 10,000 requests a second, because the database has used up its CPU core |
| Its database is killed and restarted | Healthy again within a second |

A simple server that keeps everything in memory held 30,000 requests a second on less than half a core, and then our simulator gave out. So better designs have plenty of room.

**Still open: one server that keeps everything in memory.** It has no copies either, so it never gives a stale answer. Copies on all three servers should beat it, because they have three times the CPU. If they don't, nobody has to face the new enemy problem. We test this as soon as the simulator can go further than one server can.

## Smaller changes for later (draft)

- Raise the climb by 10% at a time. Steps of 500 requests a second would take 33 minutes to reach 200,000, instead of 5.
- Allow each player one waiting run, and let a newer entry replace it, so nobody can fill the queue.
- Check answers after every stage, so a leak ends the run early.
- Let whole departments join and leave. Today a change affects one person or one file, so working out everyone's access in advance is cheap.
- Start with about 100,000 links between people, groups, folders and files. At 2,000 changes a second, a million would take 8 minutes to load.

## Build order

1. The simulator as a command-line tool, with a small version of The New Enemy on three servers.
2. Our own plain solution, to find out where it breaks. Done: it breaks early enough to keep the challenge as it is.
3. A few friends play, and we run the judge by hand.
4. The website, queue and automatic judge.
