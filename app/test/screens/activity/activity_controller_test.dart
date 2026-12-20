import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/bridge/link/activity_model.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/screens/activity/activity_controller.dart';

import '../../support/fake_link.dart';

ActivityEntryDto entry(
  ActivityKindDto kind, {
  int ts = 1,
  String? game,
  String? code,
}) =>
    ActivityEntryDto(tsMs: BigInt.from(ts), kind: kind, game: game, code: code);

void main() {
  late FakeDaemonLink link;
  late ActivityController c;

  setUp(() {
    link = FakeDaemonLink();
    c = ActivityController(link);
  });
  tearDown(() => c.dispose());

  test('load fetches 100 newest with no kind and keeps the order', () async {
    link.nextActivity = CallOk([
      entry(ActivityKindDto.sync_, ts: 2),
      entry(ActivityKindDto.error, ts: 1, code: 'backend_offline'),
    ]);
    await c.load();
    expect(link.calls.last, 'activity 100 - -');
    final r = c.result as CallOk<List<ActivityEntryDto>>;
    expect(r.value.map((e) => e.kind), [
      ActivityKindDto.sync_,
      ActivityKindDto.error,
    ]);
    expect(c.loading, isFalse);
  });

  test('a filter narrows and re-fetches with its kind; null clears', () async {
    link.nextActivity = const CallOk([]);
    await c.setFilter(ActivityKindDto.conflict);
    expect(link.calls.last, 'activity 100 - conflict');
    expect(c.filter, ActivityKindDto.conflict);
    await c.setFilter(null);
    expect(link.calls.last, 'activity 100 - -');
  });

  test('an empty log is an empty ok list', () async {
    link.nextActivity = const CallOk([]);
    await c.load();
    expect((c.result as CallOk<List<ActivityEntryDto>>).value, isEmpty);
  });

  test('a failed fetch carries the code', () async {
    link.nextActivity = const CallFailed(
      dto.ConnectionState.failed(code: 'busy', message: 'x'),
    );
    await c.load();
    final r = c.result as CallFailed<List<ActivityEntryDto>>;
    expect((r.state as dto.ConnectionState_Failed).code, 'busy');
  });

  test('a failure after a good list keeps the list', () async {
    link.nextActivity = CallOk([entry(ActivityKindDto.sync_)]);
    await c.load();
    link.nextActivity = const CallFailed(
      dto.ConnectionState.failed(code: 'busy', message: 'x'),
    );
    await c.load();
    expect(c.result, isA<CallOk<List<ActivityEntryDto>>>());
  });
}
