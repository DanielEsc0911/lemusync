import '../../bridge/link/model.dart' as dto;
import '../../design/status.dart';
import '../home/status_mapper.dart' show gameTitle;

/// The Games sort orders; `config` is the value of `ui.games.sort` (D77).
enum GamesSort {
  attention('attention'),
  name('name'),
  synced('synced');

  const GamesSort(this.config);

  final String config;

  /// An unknown or missing value means [attention].
  static GamesSort parse(Object? value) => GamesSort.values.firstWhere(
    (s) => s.config == value,
    orElse: () => GamesSort.attention,
  );
}

const _fold = {
  'á': 'a', 'à': 'a', 'â': 'a', 'ä': 'a', 'ã': 'a', 'å': 'a', //
  'é': 'e', 'è': 'e', 'ê': 'e', 'ë': 'e', //
  'í': 'i', 'ì': 'i', 'î': 'i', 'ï': 'i', //
  'ó': 'o', 'ò': 'o', 'ô': 'o', 'ö': 'o', 'õ': 'o', //
  'ú': 'u', 'ù': 'u', 'û': 'u', 'ü': 'u', //
  'ñ': 'n', 'ç': 'c',
};

/// Search folding (config-and-cli §Search folding): lowercase, then map only
/// the listed accented letters. No Unicode normalization.
String fold(String s) {
  final b = StringBuffer();
  for (final r in s.toLowerCase().runes) {
    final c = String.fromCharCode(r);
    b.write(_fold[c] ?? c);
  }
  return b.toString();
}

/// The games to show: filtered by [query] over display name and key, then
/// ordered by [sort] (D77). Pure; the screen caches the result.
List<dto.GameEntry> gamesView(
  List<dto.GameEntry> games, {
  required String query,
  required GamesSort sort,
  required LsStatus Function(dto.GameEntry) statusOf,
}) {
  final q = fold(query);
  final rows = <_Row>[];
  for (final game in games) {
    final name = gameTitle(game.name, game.key);
    final folded = fold(name);
    if (q.isNotEmpty && !folded.contains(q) && !fold(game.key).contains(q)) {
      continue;
    }
    rows.add(
      _Row(game, name, folded, switch (sort) {
        GamesSort.attention => switch (statusOf(game)) {
          LsStatus.error => 0,
          LsStatus.attention => 1,
          _ => 2,
        },
        _ => 0,
      }, sort == GamesSort.synced ? _newest(game) : null),
    );
  }
  rows.sort((a, b) {
    final g = a.group.compareTo(b.group);
    if (g != 0) return g;
    if (sort == GamesSort.synced) {
      final x = a.newest, y = b.newest;
      if (x == null && y != null) return 1;
      if (x != null && y == null) return -1;
      if (x != null && y != null) {
        final c = y.compareTo(x);
        if (c != 0) return c;
      }
    }
    return a.compareName(b);
  });
  return [for (final r in rows) r.game];
}

BigInt? _newest(dto.GameEntry game) {
  BigInt? best;
  for (final s in game.streams) {
    final ms = s.lastVersionMs;
    if (ms != null && (best == null || ms > best)) best = ms;
  }
  return best;
}

class _Row {
  _Row(this.game, this.name, this.folded, this.group, this.newest);

  final dto.GameEntry game;
  final String name;
  final String folded;
  final int group;
  final BigInt? newest;

  int compareName(_Row o) {
    var c = folded.compareTo(o.folded);
    if (c == 0) c = name.compareTo(o.name);
    if (c == 0) c = game.key.compareTo(o.game.key);
    return c;
  }
}
