using System.Text.Json;

namespace Browser.Core;

public static class JsonFile
{
    private static readonly JsonSerializerOptions Options = new() { WriteIndented = false };

    /// <summary>Reads a file, or returns defaults. A damaged file is set aside as ".bad".</summary>
    public static T Load<T>(string path) where T : new()
    {
        if (!File.Exists(path)) return new T();
        try
        {
            return JsonSerializer.Deserialize<T>(File.ReadAllText(path), Options) ?? new T();
        }
        catch (JsonException)
        {
            File.Move(path, path + ".bad", overwrite: true);
            return new T();
        }
    }

    /// <summary>Writes beside the file and swaps it in, so a crash cannot leave half a file.</summary>
    public static void Save<T>(string path, T value)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        var temp = path + ".tmp";
        File.WriteAllText(temp, JsonSerializer.Serialize(value, Options));
        File.Move(temp, path, overwrite: true);
    }
}
