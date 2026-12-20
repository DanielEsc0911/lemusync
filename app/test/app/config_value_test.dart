import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/config_value.dart';
import 'package:lemusync/bridge/link/config_model.dart';

void main() {
  test('decoded reads string, bool, number and list JSON', () {
    expect(const ConfigValueDto(json: '"dark"').decoded(), 'dark');
    expect(const ConfigValueDto(json: 'true').decoded(), true);
    expect(const ConfigValueDto(json: '300').decoded(), 300);
    expect(const ConfigValueDto(json: '["a","b"]').decoded(), ['a', 'b']);
  });

  test('malformed text is null, never a throw', () {
    expect(const ConfigValueDto(json: '{oops').decoded(), isNull);
    expect(const ConfigValueDto(json: '').decoded(), isNull);
  });
}
