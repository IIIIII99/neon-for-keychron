/* Copyright 2021 @ Keychron (https://www.keychron.com)
 * Modifications: Neon for Keychron (Unofficial Open-Source Community Project)
 * Bidirectional Bluetooth Protocol (NK-BT-LINK):
 * - Uplink (K8 Pro -> PC): Consumer Control Reserved 0x0300..0x07FF
 * - Downlink (PC -> K8 Pro): HID LED Output (CLK=ScrollLock bit 2, DATA=Kana bit 4)
 *
 * SPDX-License-Identifier: GPL-2.0-or-later
 */

#include QMK_KEYBOARD_H
#ifdef KC_BLUETOOTH_ENABLE
#    include "bluetooth.h"
#    include "battery.h"
#    include "ckbt51.h"
#    include "transport.h"
#    include "lpm.h"
#endif

// clang-format off
enum layers{
  MAC_BASE,
  MAC_FN,
  WIN_BASE,
  WIN_FN
};

const uint16_t PROGMEM keymaps[][MATRIX_ROWS][MATRIX_COLS] = {
[MAC_BASE] = LAYOUT_tkl_ansi(
     KC_ESC,   KC_BRID,  KC_BRIU,  KC_MCTL,  KC_LPAD,  RGB_VAD,  RGB_VAI,  KC_MPRV,  KC_MPLY,  KC_MNXT,  KC_MUTE,  KC_VOLD,  KC_VOLU,           KC_SNAP,   KC_SIRI,  RGB_MOD,
     KC_GRV,   KC_1,     KC_2,     KC_3,     KC_4,     KC_5,     KC_6,     KC_7,     KC_8,     KC_9,     KC_0,     KC_MINS,  KC_EQL,   KC_BSPC, KC_INS,    KC_HOME,  KC_PGUP,
     KC_TAB,   KC_Q,     KC_W,     KC_E,     KC_R,     KC_T,     KC_Y,     KC_U,     KC_I,     KC_O,     KC_P,     KC_LBRC,  KC_RBRC,  KC_BSLS, KC_DEL,    KC_END,   KC_PGDN,
     KC_CAPS,  KC_A,     KC_S,     KC_D,     KC_F,     KC_G,     KC_H,     KC_J,     KC_K,     KC_L,     KC_SCLN,  KC_QUOT,            KC_ENT,
     KC_LSFT,            KC_Z,     KC_X,     KC_C,     KC_V,     KC_B,     KC_N,     KC_M,     KC_COMM,  KC_DOT,   KC_SLSH,            KC_RSFT,            KC_UP,
     KC_LCTL,  KC_LOPTN, KC_LCMMD,                               KC_SPC,                                 KC_RCMMD, KC_ROPTN, MO(MAC_FN),KC_RCTL,  KC_LEFT,  KC_DOWN,  KC_RGHT),

[MAC_FN] = LAYOUT_tkl_ansi(
     KC_TRNS,  KC_F1,    KC_F2,    KC_F3,    KC_F4,    KC_F5,    KC_F6,    KC_F7,    KC_F8,    KC_F9,    KC_F10,   KC_F11,   KC_F12,             KC_TRNS,  KC_TRNS,  RGB_TOG,
     KC_TRNS,  BT_HST1,  BT_HST2,  BT_HST3,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,
     RGB_TOG,  RGB_MOD,  RGB_VAI,  RGB_HUI,  RGB_SAI,  RGB_SPI,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,
     KC_TRNS,  RGB_RMOD, RGB_VAD,  RGB_HUD,  RGB_SAD,  RGB_SPD,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,            KC_TRNS,
     KC_TRNS,            KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  BAT_LVL,  NK_TOGG,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,            KC_TRNS,            KC_TRNS,
     KC_TRNS,  KC_TRNS,  KC_TRNS,                                KC_TRNS,                                KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS),

[WIN_BASE] = LAYOUT_tkl_ansi(
     KC_ESC,   KC_F1,    KC_F2,    KC_F3,    KC_F4,    KC_F5,    KC_F6,    KC_F7,    KC_F8,    KC_F9,    KC_F10,   KC_F11,   KC_F12,             KC_PSCR,   KC_CTANA, RGB_MOD,
     KC_GRV,   KC_1,     KC_2,     KC_3,     KC_4,     KC_5,     KC_6,     KC_7,     KC_8,     KC_9,     KC_0,     KC_MINS,  KC_EQL,   KC_BSPC,  KC_INS,    KC_HOME,  KC_PGUP,
     KC_TAB,   KC_Q,     KC_W,     KC_E,     KC_R,     KC_T,     KC_Y,     KC_U,     KC_I,     KC_O,     KC_P,     KC_LBRC,  KC_RBRC,  KC_BSLS,  KC_DEL,    KC_END,   KC_PGDN,
     KC_CAPS,  KC_A,     KC_S,     KC_D,     KC_F,     KC_G,     KC_H,     KC_J,     KC_K,     KC_L,     KC_SCLN,  KC_QUOT,            KC_ENT,
     KC_LSFT,            KC_Z,     KC_X,     KC_C,     KC_V,     KC_B,     KC_N,     KC_M,     KC_COMM,  KC_DOT,   KC_SLSH,            KC_RSFT,             KC_UP,
     KC_LCTL,  KC_LGUI,  KC_LALT,                                KC_SPC,                                 KC_RALT,  KC_RGUI, MO(WIN_FN),KC_RCTL,  KC_LEFT,  KC_DOWN,  KC_RGHT),

[WIN_FN] = LAYOUT_tkl_ansi(
     KC_TRNS,  KC_BRID,  KC_BRIU,  KC_TASK,  KC_FILE,  RGB_VAD,  RGB_VAI,  KC_MPRV,  KC_MPLY,  KC_MNXT,  KC_MUTE,  KC_VOLD,  KC_VOLU,            KC_TRNS,  KC_TRNS,  RGB_TOG,
     KC_TRNS,  BT_HST1,  BT_HST2,  BT_HST3,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,
     RGB_TOG,  RGB_MOD,  RGB_VAI,  RGB_HUI,  RGB_SAI,  RGB_SPI,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,
     KC_TRNS,  RGB_RMOD, RGB_VAD,  RGB_HUD,  RGB_SAD,  RGB_SPD,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,            KC_TRNS,
     KC_TRNS,            KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  BAT_LVL,  NK_TOGG,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,            KC_TRNS,            KC_TRNS,
     KC_TRNS,  KC_TRNS,  KC_TRNS,                                KC_TRNS,                                KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS,  KC_TRNS)

};
// clang-format on

#ifdef KC_BLUETOOTH_ENABLE
enum nk_bt_cmd {
    NK_CMD_PING_STATUS    = 0x1,
    NK_CMD_RGB_TOGGLE     = 0x2,
    NK_CMD_RGB_ON         = 0x3,
    NK_CMD_RGB_OFF        = 0x4,
    NK_CMD_RGB_BRIGHTNESS = 0x5, // param 0..15 -> 0..255
    NK_CMD_RGB_MODE_NEXT  = 0x6,
    NK_CMD_RGB_MODE_PREV  = 0x7,
    NK_CMD_RGB_SET_HUE    = 0x8, // param 0..15 -> 0..240
    NK_CMD_NKRO_TOGGLE    = 0x9,
};

static void nk_send_consumer_pulse(uint16_t code) {
    ckbt51_send_consumer(code);
    ckbt51_send_consumer(0x0000);
}

static void nk_send_bt_battery(void) {
    if (get_transport() != TRANSPORT_BLUETOOTH || bluetooth_get_state() != BLUETOOTH_CONNECTED) {
        return;
    }

    uint8_t pct = battery_get_percentage();
    if (pct > 100) pct = 100;
    uint16_t mv       = battery_get_voltage();
    bool     charging = usb_power_connected();

    uint16_t bat_code = (uint16_t)(0x0300u | (charging ? 0x0080u : 0x0000u) | (pct & 0x007Fu));
    nk_send_consumer_pulse(bat_code);

    uint16_t clamped = mv < 2500 ? 2500 : (mv > 5050 ? 5050 : mv);
    uint16_t v_code  = (uint16_t)(0x0400u | (((clamped - 2500u) / 10u) & 0x00FFu));
    nk_send_consumer_pulse(v_code);
}

static void nk_send_bt_full_status(void) {
    nk_send_bt_battery();
#ifdef RGB_MATRIX_ENABLE
    if (get_transport() != TRANSPORT_BLUETOOTH || bluetooth_get_state() != BLUETOOTH_CONNECTED) {
        return;
    }
    uint8_t enabled = rgb_matrix_is_enabled() ? 1 : 0;
    uint8_t val7    = (uint8_t)(rgb_matrix_get_val() >> 1); // 0..127
    uint8_t mode6   = (uint8_t)(rgb_matrix_get_mode() & 0x3F);
    uint8_t hue8    = rgb_matrix_get_hue();
    nk_send_consumer_pulse((uint16_t)(0x0500u | (enabled << 7) | val7));
    nk_send_consumer_pulse((uint16_t)(0x0600u | mode6));
    nk_send_consumer_pulse((uint16_t)(0x0700u | hue8));
#endif
}

static void nk_exec_bt_cmd(uint8_t cmd, uint8_t param) {
    switch (cmd) {
        case NK_CMD_PING_STATUS:
            nk_send_bt_full_status();
            break;
#ifdef RGB_MATRIX_ENABLE
        /* All RGB downlink commands use *_noeeprom() so unauthenticated BT downlink
         * frames can never wear STM32 flash/EEPROM. */
        case NK_CMD_RGB_TOGGLE:
            rgb_matrix_toggle_noeeprom();
            nk_send_bt_full_status();
            break;
        case NK_CMD_RGB_ON:
            rgb_matrix_enable_noeeprom();
            nk_send_bt_full_status();
            break;
        case NK_CMD_RGB_OFF:
            rgb_matrix_disable_noeeprom();
            nk_send_bt_full_status();
            break;
        case NK_CMD_RGB_BRIGHTNESS: {
            uint8_t v = (uint8_t)(param * 17u); // 0..15 -> 0..255
            rgb_matrix_sethsv_noeeprom(rgb_matrix_get_hue(), rgb_matrix_get_sat(), v);
            nk_send_bt_full_status();
            break;
        }
        case NK_CMD_RGB_MODE_NEXT:
            rgb_matrix_step_noeeprom();
            nk_send_bt_full_status();
            break;
        case NK_CMD_RGB_MODE_PREV:
            rgb_matrix_step_reverse_noeeprom();
            nk_send_bt_full_status();
            break;
        case NK_CMD_RGB_SET_HUE: {
            uint8_t h = (uint8_t)(param * 16u);
            rgb_matrix_sethsv_noeeprom(h, rgb_matrix_get_sat(), rgb_matrix_get_val());
            nk_send_bt_full_status();
            break;
        }
#endif
        case NK_CMD_NKRO_TOGGLE:
            /* RAM-only toggle: intentionally avoids eeconfig_update_keymap() so
             * unauthenticated BT downlink frames can never cause STM32 flash/EEPROM wear. */
            keymap_config.nkro = !keymap_config.nkro;
            nk_send_bt_full_status();
            break;
        default:
            break;
    }
}

/* Downlink decoder: every edge of ScrollLock (CLK) shifts in Kana (DATA).
 * 16-bit frame: [magic=0xA (4b)][cmd (4b)][param (4b)][xor_crc (4b)]
 */
bool led_update_user(led_t led_state) {
    static bool     last_clk   = false;
    static uint16_t shift_reg  = 0;
    static uint8_t  bit_count  = 0;
    static uint32_t last_edge  = 0;

    if (get_transport() == TRANSPORT_BLUETOOTH && bluetooth_get_state() == BLUETOOTH_CONNECTED) {
        bool clk = led_state.scroll_lock;
        if (clk != last_clk) {
            last_clk = clk;
            if (bit_count > 0 && timer_elapsed32(last_edge) > 500UL) {
                bit_count = 0;
                shift_reg = 0;
            }
            last_edge = timer_read32();
            shift_reg = (uint16_t)((shift_reg << 1) | (led_state.kana ? 1u : 0u));
            bit_count++;

            if (bit_count >= 16) {
                uint8_t magic = (uint8_t)((shift_reg >> 12) & 0x0Fu);
                uint8_t cmd   = (uint8_t)((shift_reg >> 8) & 0x0Fu);
                uint8_t param = (uint8_t)((shift_reg >> 4) & 0x0Fu);
                uint8_t crc   = (uint8_t)(shift_reg & 0x0Fu);
                if (magic == 0x0Au && crc == ((magic ^ cmd ^ param) & 0x0Fu)) {
                    nk_exec_bt_cmd(cmd, param);
                    bit_count = 0;
                    shift_reg = 0;
                } else {
                    /* Sliding window: keep last 15 bits in case of extra leading edge */
                    bit_count = 15;
                }
            }
        }
    }
    return true;
}

void housekeeping_task_user(void) {
    static bool     sent_initial = false;
    static uint8_t  last_pct     = 0xFF;
    static bool     last_chg     = false;
    static uint32_t last_send    = 0;

    if (get_transport() != TRANSPORT_BLUETOOTH || bluetooth_get_state() != BLUETOOTH_CONNECTED) {
        sent_initial = false;
        return;
    }

    if (battery_power_on_sample()) {
        return;
    }

    uint8_t pct = battery_get_percentage();
    if (pct > 100) pct = 100;
    bool chg = usb_power_connected();

    bool changed          = (pct != last_pct) || (chg != last_chg);
    bool periodic         = sent_initial && (timer_elapsed32(last_send) >= 300000UL);
    bool debounced_change = changed && (!sent_initial || timer_elapsed32(last_send) >= 2000UL);

    if (!sent_initial || debounced_change || periodic) {
        nk_send_bt_full_status();
        sent_initial = true;
        last_pct     = pct;
        last_chg     = chg;
        last_send    = timer_read32();
    }
}

bool process_record_user(uint16_t keycode, keyrecord_t *record) {
    if (keycode == BAT_LVL && record->event.pressed) {
        nk_send_bt_full_status();
    }
    return true;
}
#endif
