# winget manifests

The release workflow fills in these templates (version, installer address and SHA-256) and attaches
`QuickFind-winget-manifests.zip` to each release. Submitting them is a pull request to
[microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs) under
`manifests/l/lakmina456/QuickFind/<version>/`; that public step is done by the maintainer.
Tokens: `__VERSION__`, `__INSTALLER_URL__`, `__INSTALLER_SHA256__`, `__PUBLISHER__`.
