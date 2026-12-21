//! 认证流程：扫码、账号密码、图形验证码、短信二次校验
use super::super::{
    AuthProvider, AuthStatus, DriverError, DriverResult, LoginStep, QrLogin, QrPoll,
};
use super::types::{
    LoginSubmitResp, PasswordLoginCtx, QrParams, QrStateResp, QrUuidResp, SmsSendResp,
};
use super::util::{self, timestamp_ms};
use super::{
    parse_json, Cloud189Driver, APP_ID, AUTH_URL, CLIENT_TYPE, QR_CLIENT_TYPE, RETURN_URL,
};
use async_trait::async_trait;
use base64::Engine;
use tracing::{debug, info, warn};
use uuid::Uuid;

impl Cloud189Driver {
    /// 提交账号密码（可能带图形验证码），处理图形验证码/短信二次校验/成功三种分支
    async fn submit_password(
        &self,
        login_id: &str,
        ctx: &PasswordLoginCtx,
        validate_code: &str,
    ) -> DriverResult<LoginStep> {
        let res = self
            .login_post(
                &format!("{AUTH_URL}/api/logbox/oauth2/loginSubmit.do"),
                &[
                    ("version", "v2.0"),
                    ("apToken", ""),
                    ("appKey", APP_ID),
                    ("pageKey", "normal"),
                    ("accountType", "02"),
                    ("userName", ctx.rsa_username.as_str()),
                    ("password", ctx.rsa_password.as_str()),
                    ("epd", ctx.rsa_password.as_str()),
                    ("validateCode", validate_code),
                    ("captchaToken", ctx.captcha_token.as_str()),
                    ("returnUrl", RETURN_URL),
                    ("dynamicCheck", "FALSE"),
                    ("clientType", CLIENT_TYPE),
                    ("cb_SaveName", "1"),
                    ("isOauth2", "false"),
                    ("state", ""),
                    ("paramId", ctx.param_id.as_str()),
                ],
                &ctx.lt,
                &ctx.req_id,
                &ctx.referer,
            )
            .await?;
        self.save_device_id_from(&res).await;
        let resp: LoginSubmitResp = parse_json(res, "loginSubmit").await?;

        // -133：设备二次校验，需短信验证码
        if resp.result == -133 {
            let mobile = if resp.mobile.is_empty() {
                ctx.mobile.clone()
            } else {
                resp.mobile.clone()
            };
            if mobile.is_empty() {
                self.drop_pwd_flow(login_id);
                warn!("账号密码登录需要短信二次校验，但服务端未返回手机号");
                return Err(DriverError::LoginFailed(
                    "需要短信二次校验，但服务端未返回手机号".into(),
                ));
            }
            let mut c = ctx.clone();
            c.mobile = mobile.clone();
            self.update_pwd_ctx(login_id, c.clone());
            let sms_res = self
                .login_post(
                    &format!("{AUTH_URL}/api/logbox/oauth2/sendSmsCodeForSecondAuth.do"),
                    &[("mobile", c.mobile.as_str()), ("appKey", APP_ID)],
                    &c.lt,
                    &c.req_id,
                    &c.referer,
                )
                .await?;
            let sms_json: SmsSendResp = parse_json(sms_res, "sendSmsCodeForSecondAuth").await?;
            if sms_json.result != 0 {
                self.drop_pwd_flow(login_id);
                warn!(
                    result = sms_json.result,
                    upstream_msg = %sms_json.msg,
                    "短信验证码发送失败"
                );
                return Err(DriverError::LoginFailed(format!(
                    "短信发送失败: {}",
                    sms_json.msg
                )));
            }
            info!("账号密码登录触发设备二次校验，已发送短信验证码");
            return Ok(LoginStep {
                state: "need_sms".into(),
                message: format!("已向 {mobile} 发送短信验证码，请查收"),
                mobile,
                captcha_image: String::new(),
                login_id: login_id.to_string(),
            });
        }

        if resp.to_url.is_empty() {
            // 失败后销毁上下文，下次需重新初始化（并刷新验证码）
            self.drop_pwd_flow(login_id);
            warn!(
                result = resp.result,
                upstream_msg = %resp.msg,
                "账号密码登录失败"
            );
            let detail = if resp.msg.is_empty() {
                format!("result={}", resp.result)
            } else {
                resp.msg
            };
            return Err(DriverError::LoginFailed(format!("登录失败: {detail}")));
        }

        let sess = match self.get_session_by_redirect("password", &resp.to_url).await {
            Ok(s) => s,
            Err(e) => {
                self.drop_pwd_flow(login_id);
                return Err(e);
            }
        };
        self.save_session(sess).await?;
        self.drop_pwd_flow(login_id);
        info!("账号密码登录成功");
        Ok(LoginStep {
            state: "ok".into(),
            message: "登录成功".into(),
            mobile: String::new(),
            captcha_image: String::new(),
            login_id: String::new(),
        })
    }
}

#[async_trait]
impl AuthProvider for Cloud189Driver {
    async fn auth_status(&self) -> AuthStatus {
        match self.current() {
            Some(s) => AuthStatus {
                logged_in: true,
                driver: "cloud189".into(),
                message: format!(
                    "已登录（{} · {}），更新于 {}",
                    s.kind,
                    if s.login_name.is_empty() {
                        "未知账号"
                    } else {
                        &s.login_name
                    },
                    s.updated_at
                ),
            },
            None => AuthStatus {
                logged_in: false,
                driver: "cloud189".into(),
                message: "未登录：请使用账号密码或天翼云盘 App 扫码登录".into(),
            },
        }
    }

    /// 扫码登录第一步：取 uuid 并返回，同时登记独立 login_id
    async fn qr_generate(&self) -> DriverResult<QrLogin> {
        let (lt, req_id, param_id, referer) = self.init_base_params().await?;
        let headers = self.login_headers(&lt, &req_id, &referer).await;
        let res = self
            .client
            .post(format!("{AUTH_URL}/api/logbox/oauth2/getUUID.do"))
            .headers(util::parse_headers(headers))
            .form(&[("appId", APP_ID)])
            .send()
            .await?;
        let json: QrUuidResp = parse_json(res, "getUUID").await?;
        if json.uuid.is_empty() {
            return Err(DriverError::Upstream("获取二维码 uuid 失败".into()));
        }
        let login_id = Uuid::new_v4().to_string();
        self.insert_qr_flow(
            login_id.clone(),
            QrParams {
                uuid: json.uuid.clone(),
                encry_uuid: json.encry_uuid,
                lt,
                req_id,
                param_id,
                referer,
            },
        );
        info!("已生成扫码登录二维码");
        Ok(QrLogin {
            qr_url: json.uuid, // 校准：二维码内容就是 uuid
            login_id,
        })
    }

    /// 扫码登录第二步：按 login_id 轮询；成功后自动换取会话并保存
    async fn qr_poll(&self, login_id: &str) -> DriverResult<QrPoll> {
        let Some(p) = self.qr_params(login_id) else {
            return Err(DriverError::LoginFlowMissing(
                "二维码已失效，请重新生成".into(),
            ));
        };
        let headers = self.login_headers(&p.lt, &p.req_id, &p.referer).await;
        let res = self
            .client
            .post(format!("{AUTH_URL}/api/logbox/oauth2/qrcodeLoginState.do"))
            .headers(util::parse_headers(headers))
            .form(&[
                ("appId", APP_ID),
                ("clientType", QR_CLIENT_TYPE),
                ("returnUrl", RETURN_URL),
                ("paramId", p.param_id.as_str()),
                ("uuid", p.uuid.as_str()),
                ("encryuuid", p.encry_uuid.as_str()),
                ("cb_SaveName", "3"),
                ("isOauth2", "false"),
                ("state", ""),
                ("date", util::login_date().as_str()),
                ("timeStamp", timestamp_ms().to_string().as_str()),
            ])
            .send()
            .await?;
        let json: QrStateResp = parse_json(res, "qrcodeLoginState").await?;
        let state = match json.status {
            0 => "confirmed",
            -106 => "waiting",
            -11002 => "scanned",
            -11001 => "expired",
            _ => "failed",
        };
        if json.status == 0 {
            if json.redirect_url.is_empty() {
                self.drop_qr_flow(login_id);
                return Err(DriverError::Upstream(
                    "扫码确认成功但未返回 redirectUrl".into(),
                ));
            }
            let sess = match self.get_session_by_redirect("qr", &json.redirect_url).await {
                Ok(s) => s,
                Err(e) => {
                    self.drop_qr_flow(login_id);
                    return Err(e);
                }
            };
            self.save_session(sess).await?;
            self.drop_qr_flow(login_id);
            info!("扫码登录成功");
            return Ok(QrPoll {
                state: "confirmed".into(),
                message: "登录成功".into(),
            });
        }
        match state {
            "waiting" | "scanned" => debug!(state, "扫码登录状态更新"),
            "expired" => warn!("扫码登录二维码已过期"),
            _ => warn!(status = json.status, "扫码登录状态异常"),
        }
        // 过期/失败即作废该流程，避免残留
        if state == "expired" || state == "failed" {
            self.drop_qr_flow(login_id);
        }
        Ok(QrPoll {
            state: state.into(),
            message: if json.msg.is_empty() {
                match state {
                    "waiting" => "等待扫码".into(),
                    "scanned" => "已扫描，请在手机上确认".into(),
                    "expired" => "二维码已过期，请刷新".into(),
                    _ => "扫码状态异常".into(),
                }
            } else {
                json.msg
            },
        })
    }

    /// 账号密码登录第一步：可能直接成功，也可能要求图形验证码或短信二次校验
    async fn password_login(&self, username: &str, password: &str) -> DriverResult<LoginStep> {
        let username = username.trim();
        if username.is_empty() || password.is_empty() {
            return Err(DriverError::InvalidInput("账号和密码不能为空".into()));
        }
        let ctx = self.init_password_ctx(username, password).await?;
        let login_id = Uuid::new_v4().to_string();
        self.insert_pwd_flow(login_id.clone(), ctx.clone());
        debug!("已初始化账号密码登录流程");

        // 判断是否需要图形验证码
        let res = self
            .login_post(
                &format!("{AUTH_URL}/api/logbox/oauth2/needcaptcha.do"),
                &[
                    ("appKey", APP_ID),
                    ("accountType", "02"),
                    ("userName", ctx.rsa_username.as_str()),
                ],
                &ctx.lt,
                &ctx.req_id,
                &ctx.referer,
            )
            .await?;
        let text = res.text().await?;
        if text.trim() != "0" {
            // 拉取验证码图片
            let img = self
                .client
                .get(format!("{AUTH_URL}/api/logbox/oauth2/picCaptcha.do"))
                .query(&[
                    ("token", ctx.captcha_token.as_str()),
                    ("REQID", ctx.req_id.as_str()),
                    ("rnd", &timestamp_ms().to_string()),
                ])
                .send()
                .await?;
            let bytes = img.bytes().await?;
            if bytes.len() > 20 {
                let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                info!("账号密码登录需要图形验证码");
                return Ok(LoginStep {
                    state: "need_captcha".into(),
                    message: "登录需要图形验证码，请输入图片中的字符".into(),
                    mobile: String::new(),
                    captcha_image: format!("data:image/png;base64,{b64}"),
                    login_id,
                });
            }
        }

        self.submit_password(&login_id, &ctx, "").await
    }

    /// 提交图形验证码（绑定 login_id）
    async fn submit_captcha(&self, login_id: &str, validate_code: &str) -> DriverResult<LoginStep> {
        let login_id = login_id.trim();
        if login_id.is_empty() {
            return Err(DriverError::InvalidInput("缺少 login_id".into()));
        }
        let code = validate_code.trim();
        if code.is_empty() {
            return Err(DriverError::InvalidInput("请输入图形验证码".into()));
        }
        debug!("提交图形验证码");
        let ctx = self.pwd_ctx(login_id)?;
        self.submit_password(login_id, &ctx, code).await
    }

    /// 提交短信验证码完成设备二次校验（短信码加密后放 epd）
    async fn sms_submit(&self, login_id: &str, code: &str) -> DriverResult<LoginStep> {
        let login_id = login_id.trim();
        if login_id.is_empty() {
            return Err(DriverError::InvalidInput("缺少 login_id".into()));
        }
        let code = code.trim();
        if code.is_empty() {
            return Err(DriverError::InvalidInput("请输入短信验证码".into()));
        }
        debug!("提交短信二次校验");
        let ctx = self.pwd_ctx(login_id)?;
        let epd = format!(
            "{}{}",
            ctx.pre,
            util::rsa_encrypt_hex(&ctx.pub_key_pem, code)?
        );
        let res = self
            .login_post(
                &format!("{AUTH_URL}/api/logbox/oauth2/submitForSecondAuth.do"),
                &[
                    ("mobile", ctx.mobile.as_str()),
                    ("appKey", APP_ID),
                    ("userName", ctx.rsa_username.as_str()),
                    ("epd", epd.as_str()),
                    ("accountType", "02"),
                    ("returnUrl", RETURN_URL),
                    ("isOauth2", "false"),
                    ("cb_SaveName", "1"),
                    ("state", ""),
                    ("paramId", ctx.param_id.as_str()),
                ],
                &ctx.lt,
                &ctx.req_id,
                &ctx.referer,
            )
            .await?;
        self.save_device_id_from(&res).await;
        let json: LoginSubmitResp = parse_json(res, "submitForSecondAuth").await?;
        if json.result != 0 || json.to_url.is_empty() {
            self.drop_pwd_flow(login_id);
            warn!(
                result = json.result,
                upstream_msg = %json.msg,
                "短信二次校验失败"
            );
            let detail = if json.msg.is_empty() {
                "未返回 toUrl"
            } else {
                json.msg.as_str()
            };
            return Err(DriverError::LoginFailed(format!("短信校验失败: {detail}")));
        }
        let sess = match self.get_session_by_redirect("password", &json.to_url).await {
            Ok(s) => s,
            Err(e) => {
                self.drop_pwd_flow(login_id);
                return Err(e);
            }
        };
        self.save_session(sess).await?;
        self.drop_pwd_flow(login_id);
        info!("短信二次校验通过，账号密码登录成功");
        Ok(LoginStep {
            state: "ok".into(),
            message: "登录成功".into(),
            mobile: String::new(),
            captcha_image: String::new(),
            login_id: String::new(),
        })
    }
}
