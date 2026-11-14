using System;
using System.Collections.Generic;

namespace RadialLauncher.Discovery.Util;

/// <summary>
/// Simple Valve Data Format (VDF/ACF) parser.
/// Parses VDF text into nested Dictionary&lt;string, object&gt; where values are string or nested dictionaries.
/// </summary>
public static class VdfParser
{
    /// <summary>
    /// Parse VDF/ACF text content into a dictionary tree.
    /// </summary>
    public static Dictionary<string, object> Parse(string text)
    {
        if (string.IsNullOrEmpty(text))
            return new Dictionary<string, object>(StringComparer.OrdinalIgnoreCase);

        var root = new Dictionary<string, object>(StringComparer.OrdinalIgnoreCase);
        var index = 0;
        ParseBlock(text, ref index, root);
        return root;
    }

    private static void ParseBlock(string text, ref int index, Dictionary<string, object> dict)
    {
        while (index < text.Length)
        {
            SkipWhitespace(text, ref index);
            if (index >= text.Length)
                break;

            var c = text[index];

            // End of current block
            if (c == '}')
            {
                index++;
                return;
            }

            // Read a quoted or unquoted token (key)
            var key = ReadToken(text, ref index);
            if (key == null)
                break;

            SkipWhitespace(text, ref index);
            if (index >= text.Length)
                break;

            // Check if next is a block or a value
            if (text[index] == '{')
            {
                index++; // skip '{'
                var child = new Dictionary<string, object>(StringComparer.OrdinalIgnoreCase);
                ParseBlock(text, ref index, child);
                dict[key] = child;
            }
            else
            {
                var value = ReadToken(text, ref index);
                dict[key] = value ?? string.Empty;
            }
        }
    }

    private static string ReadToken(string text, ref int index)
    {
        SkipWhitespace(text, ref index);
        if (index >= text.Length)
            return null;

        if (text[index] == '"')
        {
            // Quoted token
            index++; // skip opening quote
            var start = index;
            while (index < text.Length && text[index] != '"')
            {
                // Handle escaped characters
                if (text[index] == '\\' && index + 1 < text.Length)
                {
                    index += 2;
                    continue;
                }
                index++;
            }
            var token = text.Substring(start, index - start);
            // Unescape basic sequences
            token = token.Replace("\\\"", "\"").Replace("\\\\", "\\").Replace("\\n", "\n").Replace("\\t", "\t");
            if (index < text.Length)
                index++; // skip closing quote
            return token;
        }
        else
        {
            // Unquoted token (read until whitespace or special char)
            var start = index;
            while (index < text.Length && text[index] != ' ' && text[index] != '\t' &&
                   text[index] != '\r' && text[index] != '\n' && text[index] != '{' &&
                   text[index] != '}' && text[index] != '"')
            {
                index++;
            }
            if (index == start)
                return null;
            return text.Substring(start, index - start);
        }
    }

    private static void SkipWhitespace(string text, ref int index)
    {
        while (index < text.Length)
        {
            var c = text[index];
            if (c == ' ' || c == '\t' || c == '\r' || c == '\n')
            {
                index++;
                continue;
            }
            // Skip single-line comments starting with //
            if (c == '/' && index + 1 < text.Length && text[index + 1] == '/')
            {
                while (index < text.Length && text[index] != '\n')
                    index++;
                continue;
            }
            break;
        }
    }

    /// <summary>
    /// Case-insensitive string lookup in a VDF dictionary.
    /// </summary>
    public static string GetString(Dictionary<string, object> dict, string key)
    {
        if (dict == null)
            return null;

        // The dictionary uses OrdinalIgnoreCase comparer, so direct lookup works
        if (dict.TryGetValue(key, out var val))
        {
            if (val is string s)
                return s;
            return val?.ToString();
        }
        return null;
    }

    /// <summary>
    /// Case-insensitive section (nested dictionary) lookup.
    /// </summary>
    public static Dictionary<string, object> GetSection(Dictionary<string, object> dict, string key)
    {
        if (dict == null)
            return null;

        if (dict.TryGetValue(key, out var val) && val is Dictionary<string, object> section)
            return section;

        return null;
    }
}
