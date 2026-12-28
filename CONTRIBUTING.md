# Contributing

Bug reports and ideas are as useful as code. [Open an issue](https://github.com/vendettaapp/vendetta/issues/new/choose) and fill in the form.

## No sources

Vendetta includes no sources, and this project doesn't develop, name, link to or recommend any. This also applies to issues, pull
requests, screenshots, tests and example URLs. We remove such content to protect the project. Use made-up names such as "Some Scans"
and `site.example` in tests.

Screenshots must not show manga pages, other people's names or login data.

## Code

- For small fixes, open a pull request directly. For larger changes, open an issue first, so that we can agree on the approach.
- Read [Feature parity](docs/PARITY.md) before you add a feature, because every feature belongs in both apps. If you can only implement
  it on one platform, say so in the issue, and someone else may implement it on the other.
- Follow [Names and comments](docs/CODE_STYLE.md).
- Put logic that both apps need into the core, and add a test.
- [Texts](docs/TEXTS.md) are in `texts/`, in every language. If you don't speak a language, add the best translation you can and mention
  it in the pull request.
- You may use AI tools. Mention it, and make sure that you understand and have tested the code you submit.
- Contributions are licensed under the [Mozilla Public License 2.0](LICENSE), like the rest of the project. Don't copy code from apps
  licensed under the GPL.

See the README for [building and testing](README.md#build), and [Releases](docs/RELEASE.md) for publishing a version.

## Trackers

Trackers have a separate repository, [vendetta-plugins](https://github.com/vendettaapp/vendetta-plugins), with a
[guide](https://github.com/vendettaapp/vendetta-plugins/blob/main/docs/GUIDE.md).

## Forks

You may publish a modified version under the terms of the license. Give it a different name, icon and app ID (instead of
`party.cleo.vendetta`), and register your own client IDs with the trackers, so that users don't confuse it with this app.
