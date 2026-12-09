# SigmaOS-dpkg-scansources

Category: packaging
Kind: library
Language: Rust

`dpkg-scansources`-compatible `Sources` index generator. Scans a
directory (non-recursive) for `*.dsc` files and emits one stanza per
source package:

- control fields copied in order; `Source:` renamed to `Package:`
- `Directory:` set to the scanned dir argument
- `Checksums-Sha1:`/`Checksums-Sha256:`/`Files:` each get a computed
  line for the .dsc itself followed by the declared lines verbatim
- missing `Files:`-referenced files are an error
- stanzas sorted by (Package, Version)

## Usage

```sh
dpkg-scansources source-dir > Sources
```

## Library

`parse_deb822`, `parse_file_rows`, `scan_sources`, `render_entry`,
`render_sources`, `SourceEntry`, `Stanza`.

## See Also

- SigmaOS-dpkg-scanpackages — binary Packages index sibling
- SigmaOS-dpkg-buildpackage — package build pipeline
- SigmaOS-dget — source fetcher
