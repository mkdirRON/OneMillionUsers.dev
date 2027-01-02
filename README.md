# Arena

*(Working name.)*

A competition where players get a production scenario, build a system for it, and see how long it survives. Each entry runs on three small simulated servers, goes through growing load and server failures, and is ranked on scale, latency, reliability and fault tolerance.

See the [version 1 design](docs/design.md) and the [diagrams](https://claude.ai/artifact/DbPXhR5SM4p9NJymPz9rTK).

## Where things stand

The first piece is the simulator, as a command-line tool that runs on your own machine.

## Commands

```
cargo test                                            # run the tests
cargo run --example demo_server                       # start a server to practise on
cargo run --release -- http://127.0.0.1:8080 1000 60  # send it 1,000 requests a second for 60 seconds
curl http://127.0.0.1:8080/freeze                     # freeze the server for 5 seconds
```
