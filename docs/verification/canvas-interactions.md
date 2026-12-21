# Canvas and input checks

These checks use the native Rune editor. The original interaction baseline is `5f372b6`.

## Text entry

| Before | After | Why |
| --- | --- | --- |
| ![New Project text against the top of the field](../screenshots/new-project-before.png) | ![New Project text and caret centered in the field](../screenshots/new-project-after.png) | The single-line editor centers the text, caret and selection. Long names scroll horizontally. |

The test opens the New Project dialog through Rune and simulates a folder selection at `/Music/Diva`.
The images use the same synthetic name and 2× scale. The table counts empty pixels above and below each painted region.

| Surface | Before, top / bottom | After, top / bottom |
| --- | ---: | ---: |
| Project name and caret | 3 / 36 | 20 / 20 |
| Selected text | 0 / 33 | 17 / 16 |
| Find node placeholder and caret | 3 / 33 | 19 / 17 |

Before `20790f2`, the caret sat 5.75–8.25 points above center across five types of field.
A long Unicode name wrapped across three lines. The regression checks cover 1× and 2× layout, selection, text and placeholders.
The 2× check also covers horizontal scrolling and click placement.
Return confirms a field. Escape dismisses it. Text edits keep their own Undo and Redo.
