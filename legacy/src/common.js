import Gio from "gi://Gio";

export const settings = new Gio.Settings({
  schema_id: "cz.junction_rs.Junction_Rs",
  path: "/cz/junction_rs/Junction_Rs/",
});
