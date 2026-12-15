use crate::config::DEFAULT_VERIFICATION_REGEX;
use fancy_regex::Regex;

/// Extract a verification code from `content`. Keywords and regex pattern are
/// passed in (not read from the config file) so callers can share one loaded
/// config and tests run without touching `~/Library/Application Support`.
pub fn extract_verification_code(
    content: &str,
    keywords: &[String],
    regex_pattern: &str,
) -> Option<String> {
    let keyword_bounds = find_first_keyword_position(content, keywords)?;

    let candidates = extract_candidate_codes(content, regex_pattern);
    if candidates.is_empty() {
        return None;
    }

    let filtered_candidates = filter_candidates(candidates);
    if filtered_candidates.is_empty() {
        return None;
    }

    find_closest_candidate(filtered_candidates, keyword_bounds)
}

fn find_first_keyword_position(text: &str, keywords: &[String]) -> Option<(usize, usize)> {
    // Lowercase incrementally, recording for each lowercased byte which
    // original byte offset it came from, so match positions map back to
    // coordinates in `text` even when to_lowercase() changes char lengths.
    let mut lower = String::with_capacity(text.len());
    let mut offsets: Vec<usize> = Vec::with_capacity(text.len() + 1);
    for (orig_idx, ch) in text.char_indices() {
        for lc in ch.to_lowercase() {
            lower.push(lc);
            for _ in 0..lc.len_utf8() {
                offsets.push(orig_idx);
            }
        }
    }
    offsets.push(text.len());

    for keyword in keywords {
        let keyword_lower = keyword.to_lowercase();
        if keyword_lower.is_empty() {
            continue;
        }
        if let Some(pos) = lower.find(&keyword_lower) {
            let start = offsets[pos];
            let end = *offsets
                .get(pos + keyword_lower.len())
                .unwrap_or(&text.len());
            return Some((start, end));
        }
    }
    None
}

fn extract_candidate_codes(text: &str, pattern: &str) -> Vec<(String, usize)> {
    // The pattern comes from user-editable config; fall back to the default
    // instead of panicking when it is invalid.
    let re = match Regex::new(pattern) {
        Ok(re) => re,
        Err(e) => {
            log::error!(
                "Invalid verification_regex {:?}: {}; falling back to the default pattern",
                pattern,
                e
            );
            match Regex::new(DEFAULT_VERIFICATION_REGEX) {
                Ok(re) => re,
                Err(_) => return Vec::new(),
            }
        }
    };

    let mut candidates = Vec::new();

    for result in re.find_iter(text) {
        if let Ok(mat) = result {
            let code = mat.as_str();
            if code.chars().any(|c| c.is_ascii_digit()) {
                let pos = mat.start();
                candidates.push((code.to_string(), pos));
            }
        }
    }

    candidates
}

fn filter_candidates(candidates: Vec<(String, usize)>) -> Vec<(String, usize)> {
    candidates
        .into_iter()
        .filter(|(code, _)| code.matches('-').count() <= 1)
        .collect()
}

fn find_closest_candidate(
    candidates: Vec<(String, usize)>,
    keyword_bounds: (usize, usize),
) -> Option<String> {
    let (keyword_start, keyword_end) = keyword_bounds;
    let mut closest_code: Option<String> = None;
    let mut min_distance = usize::MAX;

    for (code, code_pos) in candidates {
        let code_start = code_pos;
        let code_end = code_pos + code.len();

        let distance = if code_start >= keyword_end {
            code_start - keyword_end
        } else if code_end <= keyword_start {
            keyword_start - code_end
        } else {
            0
        };

        if distance < min_distance && distance <= 100 {
            min_distance = distance;
            closest_code = Some(code);
        }
    }

    closest_code
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defaults() -> crate::config::Config {
        crate::config::Config::default()
    }

    #[test]
    fn test_extract_verification_code_comprehensive_accuracy() {
        let config = defaults();
        let test_cases = vec![
            (
                "【自如网】自如验证码 356407，有效时间为一分钟，请勿将验证码告知任何人！如非您本人操作，请及时致电4001001111",
                Some("356407".to_string()),
            ),
            (
                "【腾讯云】尊敬的腾讯云用户，您的账号（账号 ID：100022305033，昵称：724818342@qq.com）下有 1 个域名即将到期：xjp.asia 将于北京时间 2023-11-01 到期。域名过期三天后仍未续费，将会停止正常解析，为避免影响您的业务正常使用，请及时登录腾讯云进行续费：https://mc.tencent.com/N1op7G3l，详情可查看邮件或站内信。",
                None,
            ),
            (
                "【AIdea】您的验证码为：282443，请勿泄露于他人！",
                Some("282443".to_string()),
            ),
            (
                "【Microsoft】将 12345X 初始化Microsoft账户安全代码",
                Some("12345X".to_string()),
            ),
            (
                "【百度账号】验证码：534571 。验证码提供他人可能导致百度账号被盗，请勿转发或泄漏。",
                Some("534571".to_string()),
            ),
            (
                "【必胜客】116352（动态验证码），请在30分钟内填写",
                Some("116352".to_string()),
            ),
            (
                "This output contains a captcha with non-alphanumeric characters: ABCD123",
                Some("ABCD123".to_string()),
            ),
            (
                "【智谱AI】您的验证码为210465，请于3分钟内使用，若非本人操作，请忽略本短信。",
                Some("210465".to_string()),
            ),
            (
                "【倒三角】易支撑（登录）——您的账号W8406772本次登录验证码为666684，请勿泄露，有效时间5分钟，如非本人操作请忽略本短信。",
                Some("666684".to_string()),
            ),
            (
                "【APPLE】Apple ID代码为：724818。请勿与他人共享。",
                Some("724818".to_string()),
            ),
            (
                "【腾讯云】验证码：134560，5分钟内有效，为了保障您的账户安全，请勿向他人泄漏验证码信息",
                Some("134560".to_string()),
            ),
            (
                "If this was you, your verification code is: 047289 If you didn't request i： click here to deny.",
                Some("047289".to_string()),
            ),
            ("your code is 432141", Some("432141".to_string())),
            (
                "由XXXX发送，验证码：678571，验证码有效期2分钟，切勿将验证码泄露于他人。发送时间：2025-08-19 XX:XX:XX",
                Some("678571".to_string()),
            ),
            (
                "【CSDN】678571是你的验证码，有效期2分钟，切勿将验证码泄露于他人。发送时间：2025-08-19 XX:XX:XX",
                Some("678571".to_string()),
            ),
            (
                "Citi ID Code: 12345678 We'll NEVER call or text for this code.",
                Some("12345678".to_string()),
            ),
            (
                "Code is: RKJ-YP6 We'll NEVER call or text for this code.",
                Some("RKJ-YP6".to_string()),
            ),
            (
                "【google】your code is G-23414",
                Some("G-23414".to_string()),
            ),
            (
                "As a token of our appreciation, upon completing the survey, you will get a 10% discount promo code on your first payment. Your feedback is invaluable to us, and we are committed to making your experience as rewarding and effective as possible.",
                None,
            ),
            (
                "Hey LeeeSe2!A sign in attempt requires further verification because we did not recognize your device. To complete the sign in, enter the verification code on the unrecognized device. Device: Safari on macOS Verification code: 731464 If you did not attempt to sign in to your account, your password may be compromised. Visit https://github.com/settings/security to create a new, strong password for your GitHub account.If you'd like to automatically verify devices in the future, consider enabling two-factor authentication on your account. Visit https://docs.github.com/articles/configuring-two-factor-authentication to learn about two-factor authentication.If you decide to enable two-factor authentication, ensure you retain access to one or more account recovery methods. See https://docs.github.com/articles/configuring-two-factor-authentication-recovery-methods in the GitHub Help.Thanks,The GitHub Team",
                Some("731464".to_string()),
            ),
            (
                "[2025-08-21 00:47:22.775 INFO messauto::monitor::email] 邮件内容:------=_Part_153214_622935313.1755708437680
                Content-Type: text/plain; charset=GBK
                Content-Transfer-Encoding: 7bit

                code 723333
                ------=_Part_153214_622935313.1755708437680
                Content-Type: text/html; charset=GBK
                Content-Transfer-Encoding: 7bit

                ------=_Part_153214_622935313.1755708437680
                Content-Type: text/html; charset=UTF-8
                Content-Transfer-Encoding: quoted-printable

                <html>...</html>",
                Some("723333".to_string())
            ),
            (
                "【XXX】您在2024-04-02 17:23:35登录系统的动态密码为：524678",
                Some("524678".to_string())
            ),
            (
                "【倒三角】易支撑（登录）——您的账号W8406772本次登录验证码为666684，请勿泄露，有效时间5分钟，如非本人操作请忽略本短信。",
                Some("666684".to_string())
            ),
            (
                "您好, 请确认是您本人操作，用户15670006000登录验证码为:809198，有效期5分钟。[XXX统一门户]",
                Some("809198".to_string())
            ),
        ];

        let mut total_tests = 0;
        let mut passed_tests = 0;
        let mut failed_cases = Vec::new();

        for (input, expected) in test_cases {
            total_tests += 1;
            let result =
                extract_verification_code(input, &config.verification_keywords, &config.verification_regex);

            if result == expected {
                passed_tests += 1;
            } else {
                failed_cases.push((input, expected, result));
            }
        }

        println!("=== 验证码提取正确率测试结果 ===");
        println!("总测试数: {}", total_tests);
        println!("通过测试数: {}", passed_tests);
        println!("失败测试数: {}", total_tests - passed_tests);
        println!(
            "正确率: {:.2}%",
            (passed_tests as f64 / total_tests as f64) * 100.0
        );

        if !failed_cases.is_empty() {
            println!("\n=== 失败案例 ===");
            for (input, expected, result) in failed_cases {
                println!("输入: \"{}\"", input);
                println!("期望: {:?}", expected);
                println!("实际: {:?}", result);
                println!("---");
            }
        }

        assert_eq!(passed_tests, total_tests, "验证码提取正确率未达到100%");
    }

    #[test]
    fn test_invalid_regex_falls_back_to_default() {
        let config = defaults();
        let input = "【AIdea】您的验证码为：282443，请勿泄露于他人！";
        let result = extract_verification_code(input, &config.verification_keywords, "[unclosed");
        assert_eq!(result, Some("282443".to_string()));
    }

    #[test]
    fn test_keyword_position_survives_lowercase_expansion() {
        let config = defaults();
        // 'İ' (U+0130) lowercases to two chars, shifting naive byte offsets.
        let input = "İİ verification code: 246810";
        let result = extract_verification_code(input, &config.verification_keywords, &config.verification_regex);
        assert_eq!(result, Some("246810".to_string()));
    }
}
