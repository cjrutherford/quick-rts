#include "texture_bridge.h"
#include <GL/gl.h>
#include <iostream>
#include <cstring>

// Custom texture class
G_DECLARE_FINAL_TYPE(RtsTexture, rts_texture, RTS, TEXTURE, FlTextureGL)

struct _RtsTexture {
  FlTextureGL parent_instance;
  uint32_t gl_texture_id;
  uint32_t width;
  uint32_t height;
};

G_DEFINE_TYPE(RtsTexture, rts_texture, fl_texture_gl_get_type())

static void rts_texture_init(RtsTexture* self) {}

static gboolean rts_texture_populate(FlTextureGL* texture, uint32_t* target,
                                     uint32_t* name, uint32_t* width,
                                     uint32_t* height, GError** error) {
  RtsTexture* self = RTS_TEXTURE(texture);
  *target = GL_TEXTURE_2D;
  *name = self->gl_texture_id;
  *width = self->width;
  *height = self->height;
  return TRUE;
}

static void rts_texture_class_init(RtsTextureClass* klass) {
  FL_TEXTURE_GL_CLASS(klass)->populate = rts_texture_populate;
}

// Plugin implementation
static void handle_method_call(FlMethodChannel* channel,
                               FlMethodCall* method_call,
                               gpointer user_data) {
  FlTextureRegistrar* registrar = FL_TEXTURE_REGISTRAR(user_data);
  const gchar* method = fl_method_call_get_name(method_call);

  g_autoptr(FlMethodResponse) response = nullptr;

  if (strcmp(method, "registerTexture") == 0) {
    RtsTexture* texture = RTS_TEXTURE(g_object_new(rts_texture_get_type(), nullptr));
    texture->gl_texture_id = 0;
    texture->width = 0;
    texture->height = 0;

    fl_texture_registrar_register_texture(registrar, FL_TEXTURE(texture));
    int64_t texture_id = reinterpret_cast<int64_t>(texture);
    
    g_autoptr(FlValue) return_value = fl_value_new_int(texture_id);
    response = FL_METHOD_RESPONSE(fl_method_success_response_new(return_value));
  } else if (strcmp(method, "updateTexture") == 0) {
    FlValue* args = fl_method_call_get_args(method_call);
    if (fl_value_get_type(args) != FL_VALUE_TYPE_LIST || fl_value_get_length(args) < 4) {
        response = FL_METHOD_RESPONSE(fl_method_error_response_new("invalid_args", "Expected list of 4 arguments", nullptr));
    } else {
        int64_t texture_ptr = fl_value_get_int(fl_value_get_list_value(args, 0));
        int32_t gl_id = fl_value_get_int(fl_value_get_list_value(args, 1));
        int32_t width = fl_value_get_int(fl_value_get_list_value(args, 2));
        int32_t height = fl_value_get_int(fl_value_get_list_value(args, 3));

        RtsTexture* texture = reinterpret_cast<RtsTexture*>(texture_ptr);
        texture->gl_texture_id = gl_id;
        texture->width = width;
        texture->height = height;

        fl_texture_registrar_mark_texture_frame_available(registrar, FL_TEXTURE(texture));
        response = FL_METHOD_RESPONSE(fl_method_success_response_new(nullptr));
    }
  } else {
    response = FL_METHOD_RESPONSE(fl_method_not_implemented_response_new());
  }

  g_autoptr(GError) error = nullptr;
  if (!fl_method_call_respond(method_call, response, &error)) {
    g_warning("Failed to send response: %s", error->message);
  }
}

static void destroy_texture_registrar(gpointer data) {
  g_object_unref(data);
}

void texture_bridge_register_plugins(FlPluginRegistry* registry) {
  FlPluginRegistrar* registrar = fl_plugin_registry_get_registrar_for_plugin(registry, "TextureBridgePlugin");
  FlTextureRegistrar* texture_registrar = fl_plugin_registrar_get_texture_registrar(registrar);

  g_autoptr(FlStandardMethodCodec) codec = fl_standard_method_codec_new();
  FlMethodChannel* channel = fl_method_channel_new(fl_plugin_registrar_get_messenger(registrar),
                                                  "com.example.rts/texture_bridge",
                                                  FL_METHOD_CODEC(codec));
  fl_method_channel_set_method_call_handler(channel, handle_method_call, g_object_ref(texture_registrar), destroy_texture_registrar);
}
