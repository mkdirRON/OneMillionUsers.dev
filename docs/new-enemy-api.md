# The New Enemy: API contract

This is everything the simulator will ask of a player's system, and everything the system can rely on in return. Numbers are starting guesses until we measure.

## The world

- **Groups** have members. A member is a person or another group.
- **Folders** have viewers. A viewer is a person or a group.
- **Files** live in one folder at a time.

A person can see a file if they are a viewer of its folder, either directly or through a group, or through a group inside a group, and so on.

## Requests

Plain HTTP/1.1 on port 8080 of every server that accepts users. No request has a body.

| Request | Meaning | Answer |
|---|---|---|
| `PUT /groups/{group}/members/{who}` | Add a member | `204` |
| `DELETE /groups/{group}/members/{who}` | Remove a member | `204` |
| `PUT /folders/{folder}/viewers/{who}` | Add a viewer | `204` |
| `DELETE /folders/{folder}/viewers/{who}` | Remove a viewer | `204` |
| `PUT /folders/{folder}/files/{file}` | Put a file here, moving it if it was elsewhere | `204` |
| `GET /check?person={person}&file={file}` | Can this person see this file? | `200` and `{"allowed": true}` or `{"allowed": false}` |
| `GET /health` | Is this server ready? | `200` when it is |

`{who}` is `person:` or `group:` followed by a name, such as `person:bob` or `group:hr`. Every name is 1 to 64 lowercase letters, digits and hyphens.

### Example

```
PUT    /folders/leadership/viewers/group:leads      204
PUT    /groups/leads/members/person:bob             204
DELETE /groups/leads/members/person:bob             204   Bob is out
PUT    /folders/leadership/files/layoffs            204
GET    /check?person=bob&file=layoffs               200   {"allowed": false}
```

## What the system promises

1. **`204` means it's done.** Every check that starts after a `204` must reflect that change, whichever server gets the check. If the check overlaps with the change, the answer may or may not reflect it.
2. **Confirmed changes are never forgotten**, even when a server is killed.
3. **Repeating a change is harmless.** Adding a member twice, or removing one who isn't there, still gives `204`.
4. **Nothing needs creating first.** Using a new name creates it. A check on an unknown person or file gives `false`.

**When in doubt, don't guess.** A system that can't be sure of an answer should reply `503`. That counts as a failed request, but a wrong answer stops the score.

## What the simulator promises

1. Groups never contain themselves, directly or through other groups, and are nested at most 10 deep.
2. It never sends two changes to the same link at the same time. A link is one member in one group, one viewer on one folder, or one file's place.
3. Any answer other than those in the table, or no answer within 1 second, counts as a failed request. The user then tries another server, up to 3 times.
4. If any try at a change fails, that link is never judged again in that run, because a late copy of the request could still arrive and undo a newer change.
5. After starting the system, the judge waits up to 60 seconds for every server that accepts users to answer `/health`. If one doesn't, the run is Failed.
6. The system starts empty. The simulator loads the starting data through these same requests, and loading isn't scored.

## Still to decide

- How many people, groups, folders and files to start with. The first version has about 6,600 people, 1,000 groups, 500 folders and 1,000 files. We pick the real numbers by testing our own solution.
- The mix of traffic. First guess: 95 checks for every 5 changes.
