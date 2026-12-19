# Choices, dropdowns and Back

> **Planned.** This page isn't written yet.

Picking one of a few options with a choice, or one of a list with neon's dropdown; both trigger `ChoiceChanged`, so one swaps for the other, and an observer may refuse a choice by setting it back. It will cover replacing a dropdown's `DropdownOptions` while it is open, and closing open dropdowns first from a platform Back handler with `OpenDropdowns::close_all`.
