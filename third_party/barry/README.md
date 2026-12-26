# Barry, as bundled in Barry Desktop

Barry Desktop runs the command-line tools of [Barry](http://www.netdirect.ca/software/packages/barry/) 0.18.5, the
open-source BlackBerry USB toolkit. Release builds contain `bidentify`, `bjavaloader`, `btool`, `bio` and `breset`, built
from the unmodified Barry 0.18.5 source plus the patch in this folder (`barry-0.18.5-macos-arm64.patch`, which makes it
build and run natively on Apple silicon), together with the libraries they link against: libusb, glib, gettext (libintl),
pcre2 and libtar.

Barry and these libraries are separate projects under their own licenses (Barry: GPL; libusb, glib and gettext: LGPL;
libtar: BSD). Their source code is available from the upstream projects; the patch here is all that changes in Barry.
The MIT license in the repository root covers Barry Desktop's own code only.

`resources/bbtheme.py` is a small helper written for this app; it drives Barry's `bjavaloader` and `btool`.
