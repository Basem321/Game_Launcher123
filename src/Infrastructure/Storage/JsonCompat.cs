using System;
using System.Collections.Generic;
using System.Text.Json;

namespace RadialLauncher.Infrastructure.Storage
{
    public class JavaScriptSerializer
    {
        public object DeserializeObject(string json)
        {
            if (string.IsNullOrWhiteSpace(json)) return null;
            try
            {
                using (JsonDocument doc = JsonDocument.Parse(json))
                {
                    return ConvertElement(doc.RootElement.Clone());
                }
            }
            catch
            {
                return null;
            }
        }

        static object ConvertElement(JsonElement el)
        {
            switch (el.ValueKind)
            {
                case JsonValueKind.Object:
                    var dict = new Dictionary<string, object>(StringComparer.OrdinalIgnoreCase);
                    foreach (var prop in el.EnumerateObject())
                    {
                        dict[prop.Name] = ConvertElement(prop.Value);
                    }
                    return dict;

                case JsonValueKind.Array:
                    var list = new List<object>();
                    foreach (var item in el.EnumerateArray())
                    {
                        list.Add(ConvertElement(item));
                    }
                    return list.ToArray();

                case JsonValueKind.String:
                    return el.GetString();

                case JsonValueKind.Number:
                    if (el.TryGetInt64(out long l)) return l;
                    if (el.TryGetDouble(out double d)) return d;
                    return el.GetRawText();

                case JsonValueKind.True:
                    return true;

                case JsonValueKind.False:
                    return false;

                case JsonValueKind.Null:
                default:
                    return null;
            }
        }

        public string Serialize(object obj)
        {
            return JsonSerializer.Serialize(obj, new JsonSerializerOptions { WriteIndented = true });
        }
    }
}

