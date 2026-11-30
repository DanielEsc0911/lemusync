import 'package:flutter/material.dart';

import '../../l10n/generated/app_localizations.dart';
import '../icons.dart';
import '../status.dart';
import '../tokens/colors.g.dart';
import '../tokens/size.g.dart';
import '../tokens/space.g.dart';
import '../tokens/type.g.dart';

/// A text field for a passphrase, recovery key or access key. Hidden until the
/// user shows it; no autofill, suggestions, autocorrect or learning keyboard.
/// With [newSecret] it adds a length-only strength hint (no word lists).
///
/// The text is cleared when the field leaves the tree, even in a controller
/// the caller passed in. The caller still disposes a controller it created.
class SecretField extends StatefulWidget {
  const SecretField({
    super.key,
    required this.label,
    this.controller,
    this.onChanged,
    this.onSubmitted,
    this.errorText,
    this.newSecret = false,
    this.textInputAction,
  });

  final String label;
  final TextEditingController? controller;
  final ValueChanged<String>? onChanged;
  final ValueChanged<String>? onSubmitted;
  final String? errorText;

  /// Show the strength hint (a passphrase being chosen, not typed to unlock).
  final bool newSecret;
  final TextInputAction? textInputAction;

  /// Characters below which a new passphrase is called too short, and from
  /// which its length is called good.
  static const int shortBelow = 8;
  static const int goodFrom = 12;

  @override
  State<SecretField> createState() => _SecretFieldState();
}

class _SecretFieldState extends State<SecretField> {
  late final TextEditingController _own = TextEditingController();
  late final TextEditingController _controller = widget.controller ?? _own;
  bool _shown = false;

  @override
  void dispose() {
    _controller.clear();
    _own.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      spacing: LsSpace.xs,
      children: [
        TextField(
          controller: _controller,
          obscureText: !_shown,
          enableSuggestions: false,
          autocorrect: false,
          enableIMEPersonalizedLearning: false,
          keyboardType: TextInputType.visiblePassword,
          textInputAction: widget.textInputAction,
          onChanged: (v) {
            setState(() {});
            widget.onChanged?.call(v);
          },
          onSubmitted: widget.onSubmitted,
          decoration: InputDecoration(
            labelText: widget.label,
            errorText: widget.errorText,
            suffixIcon: IconButton(
              tooltip: _shown ? l.secretHide : l.secretShow,
              constraints: const BoxConstraints(
                minWidth: LsSize.target,
                minHeight: LsSize.target,
              ),
              icon: Icon(_shown ? LsIcons.hide : LsIcons.show),
              onPressed: () => setState(() => _shown = !_shown),
            ),
          ),
        ),
        if (widget.newSecret && _controller.text.isNotEmpty)
          _strength(l, c, _controller.text.length),
      ],
    );
  }

  Widget _strength(AppLocalizations l, LsColors c, int length) {
    final (tone, text) = length < SecretField.shortBelow
        ? (LsStatus.error, l.secretStrengthShort)
        : length < SecretField.goodFrom
        ? (LsStatus.attention, l.secretStrengthFair)
        : (LsStatus.synced, l.secretStrengthGood);
    return Semantics(
      liveRegion: true,
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        spacing: LsSpace.sm,
        children: [
          Icon(tone.icon, size: LsSize.iconSm, color: tone.color(c)),
          Expanded(
            child: Text(
              text,
              style: LsType.caption.copyWith(color: c.onSurfaceMuted),
            ),
          ),
        ],
      ),
    );
  }
}
