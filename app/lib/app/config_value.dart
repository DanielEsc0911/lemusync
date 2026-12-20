import 'dart:convert';

import '../bridge/link/config_model.dart';

/// Safe reading of a config value (JSON text from the daemon).
extension ConfigValueDecoding on ConfigValueDto {
  /// The decoded JSON (string, bool, number, list...), or null when the text is
  /// not valid JSON. Never throws.
  Object? decoded() {
    try {
      return jsonDecode(this.json);
    } on FormatException {
      return null;
    }
  }
}
