import 'dart:async';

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

  test('a filter change keeps the old list while loading', () async {
    link.nextActivity = CallOk([entry(ActivityKindDto.sync_)]);
    await c.load();
    link.nextActivity = const CallOk([]);
    final first = c.setFilter(ActivityKindDto.error);
    expect(c.loading, isTrue);
    expect((c.result as CallOk<List<ActivityEntryDto>>).value, hasLength(1));
    await first;
    expect(c.loading, isFalse);
  });

  test('a failed refetch keeps the list and exposes the code', () async {
    link.nextActivity = CallOk([entry(ActivityKindDto.sync_)]);
    await c.load();
    link.nextActivity = const CallFailed(
      dto.ConnectionState.failed(code: 'busy', message: 'raw'),
    );
    await c.load();
    expect(c.result, isA<CallOk<List<ActivityEntryDto>>>());
    expect(c.refreshFailure, 'busy');
    link.nextActivity = CallOk([entry(ActivityKindDto.sync_)]);
    await c.load();
    expect(c.refreshFailure, isNull);
  });

  test('disposing during an in-flight load is silent', () async {
    final gate = _Gated()..hold = Completer();
    final g = ActivityController(gate);
    final f = g.load();
    g.dispose();
    gate.hold!.complete();
    await f;
    await g.setFilter(ActivityKindDto.error);
  });

  test('rapid filter switching keeps the newest answer', () async {
    final gate = _Gated();
    final g = ActivityController(gate);
    addTearDown(g.dispose);
    final slow = Completer<void>();
    final fast = Completer<void>();
    gate.holds[ActivityKindDto.conflict] = slow;
    gate.holds[ActivityKindDto.error] = fast;
    gate.results[ActivityKindDto.conflict] = CallOk([
      entry(ActivityKindDto.conflict),
    ]);
    gate.results[ActivityKindDto.error] = CallOk([
      entry(ActivityKindDto.error),
    ]);
    final a = g.setFilter(ActivityKindDto.conflict);
    final b = g.setFilter(ActivityKindDto.error);
    fast.complete();
    await b;
    slow.complete();
    await a;
    final v = (g.result as CallOk<List<ActivityEntryDto>>).value;
    expect(v.single.kind, ActivityKindDto.error);
    expect(g.loading, isFalse);
  });
}

class _Gated extends FakeDaemonLink {
  CallResult<List<ActivityEntryDto>> result = const CallOk([]);
  Completer<void>? hold;
  final holds = <ActivityKindDto?, Completer<void>>{};
  final results = <ActivityKindDto?, CallResult<List<ActivityEntryDto>>>{};

  @override
  Future<CallResult<List<ActivityEntryDto>>> activity({
    int limit = 100,
    int? sinceMs,
    ActivityKindDto? kind,
  }) async {
    await (holds[kind] ?? hold)?.future;
    return results[kind] ?? result;
  }
}
