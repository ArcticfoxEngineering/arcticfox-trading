# Security policy

## Report a problem

Please don't open a public issue for a security problem. On this repository, open the **Security** tab and choose **Report a vulnerability**. Only you and the maintainer can see that report.

Tell us:

- the version, from the title bar of the app
- what an attacker could do
- the steps to repeat it

Never include a password, an API key, `config.toml` or `arcticfox-settings.json`.

One person maintains this project, so an answer can take some days.

## Supported versions

Only the newest release gets security fixes.

## Staying safe with the app

- Download the app only from the Releases page of this repository, and compare the SHA-256 before you install it.
- An indicator DLL runs inside the app with your own Windows rights. The app loads one that you didn't build yourself only after you allow it, but it can't check what the file does. Allow only files from people you trust.
- `config.toml` holds your API keys, and `arcticfox-settings.json` holds your data login. Don't share either file.
