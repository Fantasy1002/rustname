# Windows 11 context-menu extension

The current supported integration is the per-user registry verb under
`HKCU\Software\Classes`. Windows 11 may show it under **Show more options**.
This remains the fallback for unpackaged installs and systems where package
deployment is unavailable.

## Optional packaged integration design

A direct Windows 11 entry requires a packaged Explorer command extension. It is
not implemented by the current `rustname.exe`: the `IExplorerCommand` COM
implementation, its COM class identity, package identity, and activation
registration must ship together. Do not register an arbitrary COM class or
copy an unsigned manifest into the package repository as a substitute.

The intended sparse-package layout is:

```text
win11-package/
  AppxManifest.xml
  Assets/
  rustname.exe
  rustname-shell.dll
```

The package manifest must declare the package identity and publisher matching
the signing certificate, the external-location/sparse-package relationship,
and the Explorer context-menu extension and COM server class. The command
implementation should activate rustname with the selected shell item paths
using `--rename` and retain the same 400 ms single-instance batching behavior.

## Signing and installation

1. Build the command DLL and the normal application for the target architecture.
2. Fill in the manifest identity and publisher from the organization's
   package-signing certificate.
3. Package and register with the Windows SDK `MakeAppx`/`Add-AppxPackage`
   tooling, using the supported sparse-package external-location option.
4. Sign the package with a trusted code-signing certificate. Development
   certificates require explicit trust on every test machine.
5. Test install, update, user-level removal, and the registry fallback on a
   clean Windows 11 VM before distributing.

Unsigned or self-signed packages are not suitable for public distribution;
SmartScreen and package trust policies may block them. Store/MSIX policy and
enterprise-managed devices can also restrict sparse-package registration.

Until the COM server and signing pipeline are implemented, users should use the
classic registry entry from **Show more options** (or Shift+right-click).
