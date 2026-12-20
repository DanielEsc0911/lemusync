import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

const _entries = <(String, String)>[
  ('Space Grotesk', 'assets/fonts/SpaceGrotesk/OFL.txt'),
  ('Inter', 'assets/fonts/Inter/OFL.txt'),
  ('JetBrains Mono', 'assets/fonts/JetBrainsMono/OFL.txt'),
  ('Lucide', 'assets/licenses/lucide-ISC.txt'),
  ('Dolphin', 'assets/licenses/dolphin-GPL-2.0-or-later.txt'),
  ('Cemu', 'assets/licenses/cemu-MPL-2.0.txt'),
];

/// The packages whose license text is registered, for tests.
@visibleForTesting
List<String> get brandLicenseNames => [for (final (name, _) in _entries) name];

/// Adds the font and icon license texts to the license page.
void registerBrandLicenses() {
  for (final (package, asset) in _entries) {
    LicenseRegistry.addLicense(() async* {
      yield LicenseEntryWithLineBreaks([
        package,
      ], await rootBundle.loadString(asset));
    });
  }
}
