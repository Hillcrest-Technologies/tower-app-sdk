One app.toml per file that the router's parser (agent-c/src/runtime/apps_manifest.c)
must refuse. The first line is `# refused: <words>`: the words its sentence carries.

They are a copy of a few of tests/apps_manifest_test.c's `bad_cases`, kept as files so
`tower-app check` - which links that same parser - is held to them by
`agent-c/apps-sdk/cli/tests/cli.rs` (`check_refuses_every_refused_fixture`). A file
here whose words stop matching is a change to the parser's sentence, and that test
says which.
