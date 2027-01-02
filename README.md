# Arena

*(Working name.)*

A competition where players get a production scenario, build a system for it, and see how long it survives. Each entry runs on three small simulated servers, goes through growing load and server failures, and is ranked on scale, latency, reliability and fault tolerance.

See the [version 1 design](docs/design.md) and the [diagrams](https://claude.ai/artifact/DbPXhR5SM4p9NJymPz9rTK).

## Where things stand

The first piece is the simulator, as a command-line tool that runs on your own machine. It plays the first challenge, [The New Enemy](docs/new-enemy-api.md), at a steady rate and catches leaks and lockouts. Killing servers and raising the load come next.

The second is our own [plain solution](solutions/plain): one Postgres database, and a small app that asks it everything. It never gives a wrong answer, and on our test machine it breaks between 8,000 and 10,000 requests a second. That's the score to beat.

## Commands

```
cargo test                                  # run the tests
cargo run --release --example demo_server   # start three servers to practise on
curl http://127.0.0.1:8080/freeze           # freeze them for 5 seconds
```

Send them 1,000 requests a second for 60 seconds:

```
cargo run --release -- 1000 60 http://127.0.0.1:8080 http://127.0.0.1:8081 http://127.0.0.1:8082
```

To see a system break, start the servers so that they hear about each other's changes 100 ms late:

```
cargo run --release --example demo_server late
```

Start our plain solution and play against it. This needs Docker:

```
docker compose -f solutions/plain/compose.yaml up --build --wait
cargo run --release -- 1000 20 http://127.0.0.1:8080 http://127.0.0.1:8081
```

Kill its database while the traffic runs, and start it again:

```
docker kill plain-db-1 && docker start plain-db-1
```

Stop it and delete its data:

```
docker compose -f solutions/plain/compose.yaml down --volumes
```
