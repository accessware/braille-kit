# liblouis tables

These are the braille tables from the [liblouis](https://github.com/liblouis/liblouis) 3.40.0 release. With the `embedded-tables` feature, which is on by default, the build packs them into the library. Then every platform has them, and you do not need to install anything.

They come from a release, not from the liblouis repository. A release includes the tables that its build generates, such as Dutch `nl-NL-g0.utb` and `nl-chardefs.uti`. The repository keeps only m4 templates for these. The hyphenation dictionaries (`*.dic`), the templates, and the build files are left out.

## Patches

`patches/` holds fixes to the tables that liblouis has not released yet. Each patch is named after its pull request. The tables here already have the patches applied. When you update the tables, apply the patches again on top of the new release.

- `2181-ueb-curly-apostrophes-forward-only.patch`, [liblouis#2181](https://github.com/liblouis/liblouis/pull/2181): in `en-ueb-g2.ctb`, the curly apostrophe variants are forward-only. So back-translation gives the plain apostrophe, and does not choose between rules for the same cells.
- `2196-it-comp6-math-context-without-lookback.patch`, [liblouis#2196](https://github.com/liblouis/liblouis/pull/2196): in `it-it-comp6.utb`, two rules that open the math context check for letters without stepping back with `_`. louis-rs refuses a step back in the middle of a test, so without this fix the table does not load.
- `2197-th-g2-drop-always-true-check.patch`, [liblouis#2197](https://github.com/liblouis/liblouis/pull/2197): in `th-g2.ctb`, a rule drops a check that is always true and that stepped back with `_` in the middle of its test. Without this fix, louis-rs does not load the table.

When a release includes a fix, delete its patch.

## Updating

Unpack `tables/` and `COPYING.LESSER` from a newer release. Delete the same files again, apply the patches that are still needed, and change the release number at the top of this file:

```sh
cd liblouis
rm -r tables
tar -xzf liblouis-<version>.tar.gz --strip-components=1 liblouis-<version>/tables liblouis-<version>/COPYING.LESSER
rm tables/Makefile.am tables/Makefile.in tables/README tables/maketablelist.sh tables/*.in tables/*.dic
cd ..
for patch in liblouis/patches/*.patch; do git apply --directory=liblouis "$patch"; done
```

On Windows, give `tar` the `--force-local` option. Without it, `tar` reads `C:` in a path as a remote host.

## License

The tables use the GNU Lesser General Public License, version 2.1 or later (`COPYING.LESSER`). A few tables use version 3 or later, as their headers say: `Es-Es-G0.utb`, `et-g0.utb`, `is-chardefs6.cti`, `is-chardefs8.cti`, `pt-pt-g2.ctb`, and the Serbian `sr-*` tables.
